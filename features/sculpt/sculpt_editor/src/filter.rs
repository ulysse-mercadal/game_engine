use crate::actions::unknown;
use crate::target::{Space, Target};
use crate::texture::View;
use crate::whole::{Changed, Job, edited};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, FieldLook, Prepared};
use engine_api::Task;
use engine_api::ecs::{Component, Entity};
use glam::{Mat3, Vec3};
use sculpt_editor_types::{SculptFilterKind, sculpt_filters};
use sculpt_types::{FilterWay, FilterWork, SculptEdit, SculptFilter, SculptInput};
use std::sync::Arc;

/// The largest amount, one way or the other.
pub const MOST: f32 = 20.0;

/// Changes the shape of a whole sculpture at once, such as smoothing it. It leaves what is protected and what is put away.
/// Lengths are those of the mesh, before the size of its object.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "sculpt.filter")]
pub struct FilterSculpture {
    /// The mesh, or the last selected object. It must be one that can be edited.
    pub object: Option<Entity>,
    /// What to do. `filter_smooth`, `filter_smooth_surface` that keeps the volume, `filter_relax` that evens the faces, and
    /// `filter_relax_groups` for the borders of the groups of faces only go one way. `filter_sharpen`, `filter_details`,
    /// `filter_inflate`, `filter_scale`, `filter_sphere` and `filter_random` do the opposite below 0. They all start with
    /// `sculpt.`. Other plugins can add more.
    pub filter: String,
    /// How strong it is. 1 is already a lot.
    pub amount: f32,
    /// The axes that the surface can move along: X, Y and Z.
    pub axes: [bool; 3],
    /// Which axes these are.
    pub axes_of: AxesOf,
    /// How the user sees the world, for the axes of their screen.
    pub view: View,
    /// What the filters that resize or make a sphere are done around, in the world. The origin of the object without it.
    pub pivot: Option<Vec3>,
    /// A face whose group is the only one that moves. Without it, all the mesh does.
    pub only_group_of: Option<u32>,
    /// Another number gives another result, for what is at random.
    pub seed: u32,
}

/// Whose axes to use.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum AxesOf {
    #[default]
    Object,
    World,
    /// X to the right of the screen, Y up, and Z toward the user.
    View,
}

impl Default for FilterSculpture {
    fn default() -> Self {
        Self {
            object: None,
            filter: "sculpt.filter_smooth".to_owned(),
            amount: 0.5,
            axes: [true; 3],
            axes_of: AxesOf::default(),
            view: View::default(),
            pivot: None,
            only_group_of: None,
            seed: 0,
        }
    }
}

/// How the action is shown.
pub fn look() -> ActionLook<FilterSculpture> {
    let most = f64::from(MOST);
    ActionLook::new("Filter the sculpture")
        .field(FieldLook::new("amount", "Strength").limits(-most, most))
        .field(FieldLook::new("axes", "Axes"))
}

impl FilterSculpture {
    /// The mesh to change, and the filter.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    ///
    /// # Errors
    ///
    /// Fails if there is no such filter or face, or if nothing can be sculpted.
    fn target(&self, ctx: &ActionContext) -> Result<(Target, SculptFilterKind), ActionError> {
        ctx.check_stopped()?;
        let all = sculpt_filters(ctx.extensions);
        let Some(kind) = all.iter().find(|kind| kind.id == self.filter) else {
            let known: Vec<_> = all.iter().map(|kind| kind.id).collect();
            return Err(unknown(&self.filter, &known));
        };
        if self.amount < 0.0 && kind.way == FilterWay::ByPasses {
            return Err(ActionError::new(tr("This filter only goes one way")));
        }
        if self.axes == [false; 3] {
            return Err(ActionError::new(tr("Nothing moves without an axis")));
        }
        let object = ctx.object(self.object)?;
        let target = Target::find(ctx.world, Some(object));
        let target = target.map_err(|missing| ActionError::new(missing.help()))?;
        let count = target.mesh.count(Domain::Face);
        if self
            .only_group_of
            .is_some_and(|face| face as usize >= count)
        {
            return Err(ActionError::new(tr("The mesh does not have this face")));
        }
        Ok((target, *kind))
    }

    /// The filter for a sculpture.
    ///
    /// # Arguments
    ///
    /// * `kind` - What it does.
    /// * `space` - Where the object is.
    /// * `input` - The sculpture.
    pub fn held(
        &self,
        kind: &SculptFilterKind,
        space: &Space,
        input: &SculptInput,
    ) -> SculptFilter {
        let is_away = input.mesh.values::<bool>(Domain::Vertex, names::HIDDEN);
        let is_away = |vertex: u32| is_away.is_some_and(|hidden| hidden[vertex as usize]);
        let group = self.only_group_of.map(|face| input.groups[face as usize]);
        let counts = |face: u32| {
            let is_in = group.is_none_or(|group| input.groups[face as usize] == group);
            is_in && !input.hidden[face as usize]
        };
        let free = (0..).zip(input.mask).map(|(vertex, mask)| {
            let mut faces = input.topology.vertex_faces(vertex).peekable();
            let is_in = match faces.peek() {
                Some(_) => faces.any(counts),
                None => group.is_none() && !is_away(vertex),
            };
            if is_in { 1.0 - mask } else { 0.0 }
        });
        let pivot = self
            .pivot
            .map(|pivot| space.to_mesh.transform_point3(pivot));
        SculptFilter {
            effect: kind.effect,
            way: kind.way,
            center: pivot.unwrap_or_default(),
            seed: self.seed,
            axes: self.axes,
            to_axes: match self.axes_of {
                AxesOf::Object => Mat3::IDENTITY,
                AxesOf::World => space.to_world.matrix3.into(),
                AxesOf::View => self.view.camera(space).to_eye.matrix3.into(),
            },
            free: free.collect(),
            groups: input.groups.to_vec(),
        }
    }

    /// The work to do.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    ///
    /// # Errors
    ///
    /// Fails if the action cannot be done.
    fn job(&self, ctx: &ActionContext) -> Result<Job, ActionError> {
        let (target, kind) = self.target(ctx)?;
        let (action, space) = (self.clone(), target.space);
        let work = move |mesh: &Arc<EditMesh>, topology: &Arc<Topology>| {
            let mut new = EditMesh::clone(mesh);
            let object = edited(&mut new, topology, |input| {
                let filter = action.held(&kind, &space, &input);
                let mut work = FilterWork::new(filter, mesh.clone(), topology.clone());
                Ok(SculptEdit::Places(work.go_to(action.amount)))
            })?;
            Ok(Changed { mesh: new, object })
        };
        Ok(Job {
            target,
            label: kind.label,
            work: Box::new(work),
        })
    }
}

impl Action for FilterSculpture {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        self.target(ctx).map(drop)
    }

    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let job = self.job(ctx).ok()?;
        if job.is_ready(ctx, self) {
            return None;
        }
        Some(job.prepare(ctx, self.clone()))
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.job(ctx)?.finish(ctx, &self)
    }
}
