use crate::actions::unknown;
use crate::axes::AxesOf;
use crate::cloth_panel;
use crate::colors::cover;
use crate::target::{Space, Target};
use crate::texture::View;
use crate::whole::{Changed, Job, edited};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, FieldLook, Prepared};
use engine_api::Task;
use engine_api::ecs::{Component, Entity};
use glam::{Vec3, Vec4};
use modeling_types::Sculpture;
use sculpt_editor_types::{SculptFilterKind, sculpt_filters};
use sculpt_types::{ClothFeel, FilterEffect, FilterWork, SculptFilter, SculptInput};
use std::sync::Arc;

/// The largest amount, one way or the other.
pub const MOST: f32 = 20.0;

/// Changes the shape or the colors of a whole sculpture at once, such as smoothing it. It leaves what is protected and what is put away.
/// Lengths are those of the mesh, before the size of its object.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "sculpt.filter")]
pub struct FilterSculpture {
    /// The mesh, or the last selected object. It must be one that can be edited.
    pub object: Option<Entity>,
    /// What to do. `filter_smooth`, `filter_smooth_surface` that keeps the volume, `filter_relax` that evens the faces,
    /// and `filter_relax_groups` for the borders of the groups of faces only go one way. `filter_sharpen`,
    /// `filter_details`, `filter_inflate`, `filter_scale`, `filter_sphere` and `filter_random` do the opposite below 0, as
    /// `filter_erase_relief` that removes the details that a mesh has on several levels.
    /// They all start with `sculpt.`. Other plugins can add more. These move the mesh as cloth, and do the opposite
    /// below 0: `cloth_gravity`, `cloth_inflate`, `cloth_grow`, `cloth_pinch` and `cloth_scale`. These change the
    /// colors: `color_fill` lays `color` and removes the colors below 0, `color_smooth` only goes one way, and
    /// `color_hue`, `color_saturation`, `color_value`, `color_brightness`, `color_contrast`, `color_red`, `color_green`
    /// and `color_blue` only change what is painted.
    pub filter: String,
    /// How strong it is. 1 is already a lot.
    pub amount: f32,
    /// What a filter lays if it adds a color, as red, green and blue on a screen, from 0 to 1. Without it, what the user chose.
    pub color: Option<Vec3>,
    /// What the cloth is made of, for a filter that moves some. All the mesh is cloth, so what says where it is does not
    /// count. Its mass only counts for a filter that pushes it, not for `cloth_grow`. Without it, what the user chose.
    pub cloth: Option<ClothFeel>,
    /// The axes that the surface can move along: X, Y and Z.
    pub axes: [bool; 3],
    /// Which axes these are.
    pub axes_of: AxesOf,
    /// How the user sees the world, for the axes of their screen.
    pub view: View,
    /// What the filters that resize, make a sphere or pull cloth are done around, in the world. The origin of the object without it.
    pub pivot: Option<Vec3>,
    /// A face whose group is the only one that moves. Without it, all the mesh does.
    pub only_group_of: Option<u32>,
    /// Another number gives another result, for what is at random.
    pub seed: u32,
}

impl Default for FilterSculpture {
    fn default() -> Self {
        Self {
            object: None,
            filter: "sculpt.filter_smooth".to_owned(),
            amount: 0.5,
            color: None,
            cloth: None,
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
        .field(cloth_panel::look())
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
        if self.amount < 0.0 && !kind.goes_both_ways() {
            return Err(ActionError::new(tr("This filter only goes one way")));
        }
        if self.axes == [false; 3] && !kind.changes_colors() {
            return Err(ActionError::new(tr("Nothing moves without an axis")));
        }
        let is_valid =
            |feel: ClothFeel| matches!(kind.effect, FilterEffect::Cloth(_)) && feel.is_valid();
        if !self.cloth.is_none_or(is_valid) {
            return Err(ActionError::new(tr("This filter cannot move such cloth")));
        }
        let object = ctx.object(self.object)?;
        let target = Target::now(ctx.world, object)?;
        let count = target.mesh.count(Domain::Face);
        if self
            .only_group_of
            .is_some_and(|face| face as usize >= count)
        {
            return Err(ActionError::new(tr("The mesh does not have this face")));
        }
        Ok((target, *kind))
    }

    /// The filter for a sculpture, without [goals](sculpt_types::FilterInput::goals).
    ///
    /// # Arguments
    ///
    /// * `kind` - What it does.
    /// * `space` - Where the object is.
    /// * `color` - What it lays, see [`cover`].
    /// * `cloth` - What the cloth is made of, see [`cloth_panel::chosen`].
    /// * `input` - The sculpture.
    pub fn held(
        &self,
        kind: &SculptFilterKind,
        space: &Space,
        color: Vec4,
        cloth: ClothFeel,
        input: &SculptInput,
    ) -> SculptFilter {
        let group = self.only_group_of.map(|face| input.groups[face as usize]);
        let pivot = self
            .pivot
            .map(|pivot| space.to_mesh.transform_point3(pivot));
        SculptFilter {
            effect: kind.effect,
            way: kind.way,
            center: pivot.unwrap_or_default(),
            color,
            cloth,
            down: space
                .to_mesh
                .transform_vector3(Vec3::NEG_Y)
                .normalize_or_zero(),
            goals: Vec::new(),
            seed: self.seed,
            axes: self.axes,
            to_axes: self.axes_of.of_mesh(space, &self.view),
            free: input.free(group),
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
        let color = cover(self.color, ctx.session);
        let cloth = cloth_panel::chosen(self.cloth, ctx.session);
        let sculpture = target.sculpture.clone();
        let work = move |mesh: &Arc<EditMesh>, topology: &Arc<Topology>| {
            let mut new = EditMesh::clone(mesh);
            let object = edited(&mut new, topology, |input| {
                let filter = SculptFilter {
                    goals: goals(&kind, &sculpture)?,
                    ..action.held(&kind, &space, color, cloth, &input)
                };
                let mut work = FilterWork::new(filter, mesh.clone(), topology.clone());
                Ok(work.go_to(action.amount))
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

/// Where a filter brings each vertex. Empty if it does not ask for it.
///
/// # Arguments
///
/// * `kind` - The filter.
/// * `sculpture` - What it changes.
///
/// # Errors
///
/// If it needs something that is not there, with a sentence to translate.
pub fn goals(kind: &SculptFilterKind, sculpture: &Sculpture) -> Result<Vec<Vec3>, &'static str> {
    kind.goals.map_or(Ok(Vec::new()), |goals| goals(sculpture))
}
