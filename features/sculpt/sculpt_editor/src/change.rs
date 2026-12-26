use crate::actions::unknown;
use crate::sculptor::Sculptor;
use crate::target::Target;
use bevy_reflect::Reflect;
use edit_mesh_types::{AttributeValue, Domain, EditMesh, ReplaceMesh, Topology, names};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, FieldLook, Prepared};
use engine_api::Task;
use engine_api::ecs::{Component, Entity, Resource};
use sculpt_editor_types::{SculptCommand, sculpt_commands};
use sculpt_types::{SculptEdit, SculptInput, groups_of, is_same_sculpture, is_same_view, mask_of};
use std::sync::Arc;

/// The most times that a command can be done at once.
const MOST_TIMES: u32 = 100;

/// Changes a whole sculpture at once: what is protected from the brushes, its groups of faces, or what is put away.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "sculpt.change")]
pub struct ChangeSculpture {
    /// The mesh, or the last selected object. It must be one that can be edited.
    pub object: Option<Entity>,
    /// What to do. For the mask: `mask_all`, `mask_none`, `mask_invert`, `mask_smooth`, `mask_sharpen`, `mask_grow`,
    /// `mask_shrink`, `mask_more_contrast`, `mask_less_contrast`, or a new one from `mask_hollows`, `mask_borders`,
    /// `mask_group_borders`, `mask_random`, `mask_random_groups`, `mask_random_parts`. A new group of faces from
    /// `group_mask`, `group_visible`, `group_selected`. The group of `face`: `group_grow`, `group_shrink`. All the groups
    /// again: `group_parts`, `group_borders`, `group_materials`, `group_normals`, `group_seams`, `group_creases`,
    /// `group_bevels`, `group_sharp`, `group_colors`. What is visible: `show_all`, `show_group`, `hide_group`,
    /// `show_others`, `hide_masked`, `show_more`, `show_less`. They all start with `sculpt.`. Other plugins can add more.
    pub command: String,
    /// The face whose group counts, for what needs one. Without it, the last one that the user pointed at.
    pub face: Option<u32>,
    /// How many times to do it. A mask grows by one edge each time.
    pub times: u32,
    /// Another number gives another result, for what is at random.
    pub seed: u32,
}

/// The mesh once it is changed, computed in the background. It is in the session until the action takes it.
#[derive(Resource)]
#[resource(id = "sculpt.changed")]
struct Ready {
    action: ChangeSculpture,
    before: Arc<EditMesh>,
    /// Or why there is none, to translate.
    after: Result<Arc<EditMesh>, &'static str>,
}

impl Default for ChangeSculpture {
    fn default() -> Self {
        Self {
            object: None,
            command: "sculpt.mask_invert".to_owned(),
            face: None,
            times: 1,
            seed: 0,
        }
    }
}

/// How the action is shown.
pub fn look() -> ActionLook<ChangeSculpture> {
    let times = FieldLook::new("times", "Times").limits(1.0, f64::from(MOST_TIMES));
    ActionLook::new("Change the sculpture").field(times)
}

impl ChangeSculpture {
    /// A command for the selected object, done once.
    ///
    /// # Arguments
    ///
    /// * `command` - The command.
    /// * `face` - The one that the user points at, if there is one.
    pub fn new(command: &SculptCommand, face: Option<u32>) -> Self {
        Self {
            command: command.id.to_owned(),
            face,
            ..Self::default()
        }
    }

    /// What to change, and how.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    fn target(&self, ctx: &ActionContext) -> Result<(Target, SculptCommand), ActionError> {
        ctx.check_stopped()?;
        let all = sculpt_commands(ctx.extensions);
        let Some(command) = all.iter().find(|command| command.id == self.command) else {
            let known: Vec<_> = all.iter().map(|command| command.id).collect();
            return Err(unknown(&self.command, &known));
        };
        let object = ctx.object(self.object)?;
        let target = Target::find(ctx.world, Some(object));
        let target = target.map_err(|missing| ActionError::new(missing.help()))?;
        let count = target.mesh.count(Domain::Face);
        if self.face.is_some_and(|face| face as usize >= count) {
            return Err(ActionError::new(tr("The mesh does not have this face")));
        }
        Ok((target, *command))
    }

    /// The face to point at, if there is one.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `target` - The mesh.
    fn pointed(&self, ctx: &ActionContext, target: &Target) -> Option<u32> {
        let sculptor = ctx.session.get::<Sculptor>();
        let last = || sculptor.and_then(|it| it.pointed(target.object));
        let face = self.face.or_else(last);
        face.filter(|face| (*face as usize) < target.mesh.count(Domain::Face))
    }

    /// The mesh once it is changed. It stops early if the command cannot be done as many times.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - What is around each element of the mesh.
    /// * `command` - What to do.
    /// * `face` - The one that the user points at.
    ///
    /// # Errors
    ///
    /// Fails if the command cannot be done at all, with the reason, to translate.
    fn changed(
        &self,
        mesh: &EditMesh,
        topology: &Topology,
        command: SculptCommand,
        face: Option<u32>,
    ) -> Result<EditMesh, &'static str> {
        let mut mesh = mesh.clone();
        for time in 0..self.times {
            let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
            let hidden =
                hidden.map_or_else(|| vec![false; mesh.count(Domain::Face)], <[bool]>::to_vec);
            let edit = (command.change)(&SculptInput {
                mesh: &mesh,
                topology,
                mask: &mask_of(&mesh),
                groups: &groups_of(&mesh),
                hidden: &hidden,
                face,
                seed: self.seed,
            });
            match edit {
                Ok(edit) => apply(&mut mesh, topology, edit),
                Err(reason) if time == 0 => return Err(reason),
                Err(_) => break,
            }
        }
        Ok(mesh)
    }
}

impl Action for ChangeSculpture {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        self.target(ctx).map(drop)
    }

    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let (target, command) = self.target(ctx).ok()?;
        let face = self.pointed(ctx, &target);
        let action = self.clone();
        let sculptor = ctx.session.get::<Sculptor>();
        let topology = sculptor.and_then(|it| it.topology(&target.mesh));
        Some(ctx.tasks.start(move || -> Prepared {
            let topology = topology.unwrap_or_else(|| Arc::new(Topology::new(&target.mesh)));
            let after = action.changed(&target.mesh, &topology, command, face);
            let ready = Ready {
                action,
                before: target.mesh,
                after: after.map(Arc::new),
            };
            Box::new(move |session| session.insert(ready))
        }))
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (target, command) = self.target(ctx)?;
        let ready = ctx.session.remove::<Ready>();
        let is_it = |it: &Ready| it.action == self && Arc::ptr_eq(&it.before, &target.mesh);
        let mesh = match ready.filter(is_it) {
            Some(ready) => ready.after,
            None => {
                let topology = Topology::new(&target.mesh);
                let face = self.pointed(ctx, &target);
                let after = self.changed(&target.mesh, &topology, command, face);
                after.map(Arc::new)
            }
        };
        let mesh = mesh.map_err(|reason| ActionError::new(tr(reason)))?;
        if is_same_sculpture(&mesh, &target.mesh) && is_same_view(&mesh, &target.mesh) {
            return Err(ActionError::new(tr("Nothing would change")));
        }
        let change = ReplaceMesh {
            path: target.path,
            mesh: Some(mesh),
        };
        ctx.commands.run(tr(command.label), change);
        Ok(())
    }
}

/// Changes a mesh. What is put away keeps its mask.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each element of the mesh.
/// * `edit` - What it becomes.
fn apply(mesh: &mut EditMesh, topology: &Topology, edit: SculptEdit) {
    match edit {
        SculptEdit::Mask(mut mask) => {
            if let Some(hidden) = mesh.values::<bool>(Domain::Vertex, names::HIDDEN) {
                let old = mask_of(mesh);
                let hidden = hidden
                    .iter()
                    .zip(&old)
                    .map(|(is_it, old)| is_it.then_some(*old));
                let kept = mask.iter_mut().zip(hidden);
                kept.for_each(|(new, old)| *new = old.unwrap_or(*new));
            }
            store(mesh, Domain::Vertex, names::MASK, mask);
        }
        SculptEdit::Groups(groups) => store(mesh, Domain::Face, names::GROUP, groups),
        SculptEdit::Hidden(hidden) => hide(mesh, topology, &hidden),
    }
}

/// Gives new values to a mesh, and forgets them if none of them counts.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - What has the values.
/// * `name` - The one of the values.
/// * `values` - The values.
fn store<T: AttributeValue + PartialEq>(
    mesh: &mut EditMesh,
    domain: Domain,
    name: &str,
    values: Vec<T>,
) {
    match values.iter().all(|value| *value == T::default()) {
        true => _ = mesh.remove_values(domain, name),
        false => mesh.values_mut::<T>(domain, name).copy_from_slice(&values),
    }
}

/// Puts faces away, with the edges and the vertices that only they use. Those that no face uses stay as they are, unless
/// everything is shown.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each element of the mesh.
/// * `faces` - Whether each face is put away.
fn hide(mesh: &mut EditMesh, topology: &Topology, faces: &[bool]) {
    if !faces.contains(&true) {
        for domain in [Domain::Vertex, Domain::Edge, Domain::Face] {
            mesh.remove_values(domain, names::HIDDEN);
        }
        return;
    }
    let is_left = |users: &mut dyn Iterator<Item = u32>, is_hidden: bool| {
        let mut users = users.peekable();
        match users.peek() {
            Some(_) => users.all(|face| faces[face as usize]),
            None => is_hidden,
        }
    };
    let edges = mesh.values_mut::<bool>(Domain::Edge, names::HIDDEN);
    for (edge, is_hidden) in (0..).zip(edges) {
        *is_hidden = is_left(&mut topology.edge_faces(edge), *is_hidden);
    }
    let vertices = mesh.values_mut::<bool>(Domain::Vertex, names::HIDDEN);
    for (vertex, is_hidden) in (0..).zip(vertices) {
        *is_hidden = is_left(&mut topology.vertex_faces(vertex), *is_hidden);
    }
    let own = mesh.values_mut::<bool>(Domain::Face, names::HIDDEN);
    own.copy_from_slice(faces);
}
