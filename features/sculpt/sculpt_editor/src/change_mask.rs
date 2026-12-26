use crate::actions::unknown;
use crate::sculptor::Sculptor;
use crate::target::Target;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, ReplaceMesh, Topology, names};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, FieldLook, Prepared};
use engine_api::Task;
use engine_api::ecs::{Component, Entity, Resource};
use sculpt_editor_types::{MaskChange, mask_changes};
use sculpt_types::{MaskInput, is_same_sculpture, mask_of};
use std::sync::Arc;

/// The most times that a change can be done at once.
const MOST_TIMES: u32 = 100;

/// Changes what is protected from the brushes that sculpt, on the whole mesh.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "sculpt.change_mask")]
pub struct ChangeMask {
    /// The mesh, or the last selected object. It must be one that can be edited.
    pub object: Option<Entity>,
    /// What to do. On all the mesh: `mask_all`, `mask_none`. From the mask that is there: `mask_invert`, `mask_smooth`,
    /// `mask_sharpen`, `mask_grow`, `mask_shrink`, `mask_more_contrast`, `mask_less_contrast`. A new mask from the shape:
    /// `mask_hollows`, `mask_borders`. At random: `mask_random`, `mask_random_parts`. They all start with `sculpt.`. Other
    /// plugins can add more.
    pub change: String,
    /// How many times to do it. A mask grows by one edge each time.
    pub times: u32,
    /// Another number gives another mask at random.
    pub seed: u32,
}

/// The mesh with its new mask, computed in the background. It is in the session until the action takes it.
#[derive(Resource)]
#[resource(id = "sculpt.new_mask")]
struct Ready {
    action: ChangeMask,
    before: Arc<EditMesh>,
    after: Arc<EditMesh>,
}

impl Default for ChangeMask {
    fn default() -> Self {
        Self {
            object: None,
            change: "sculpt.mask_invert".to_owned(),
            times: 1,
            seed: 0,
        }
    }
}

/// How the action is shown.
pub fn look() -> ActionLook<ChangeMask> {
    let times = FieldLook::new("times", "Times").limits(1.0, f64::from(MOST_TIMES));
    ActionLook::new("Change the mask").field(times)
}

impl ChangeMask {
    /// A change of the selected object, done once.
    ///
    /// # Arguments
    ///
    /// * `change` - The change.
    pub fn new(change: &MaskChange) -> Self {
        Self {
            change: change.id.to_owned(),
            ..Self::default()
        }
    }

    /// What to change, and how.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    fn target(&self, ctx: &ActionContext) -> Result<(Target, MaskChange), ActionError> {
        ctx.check_stopped()?;
        let all = mask_changes(ctx.extensions);
        let Some(change) = all.iter().find(|change| change.id == self.change) else {
            let known: Vec<_> = all.iter().map(|change| change.id).collect();
            return Err(unknown(&self.change, &known));
        };
        let object = ctx.object(self.object)?;
        let target = Target::find(ctx.world, Some(object));
        let target = target.map_err(|missing| ActionError::new(missing.help()))?;
        Ok((target, *change))
    }

    /// The mesh with its new mask. What is hidden keeps its own.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - What is around each element of the mesh.
    /// * `change` - What to do.
    fn changed(&self, mesh: &EditMesh, topology: &Topology, change: MaskChange) -> EditMesh {
        let mut mask = mask_of(mesh);
        for _ in 0..self.times {
            let input = MaskInput {
                mesh,
                topology,
                mask: &mask,
                seed: self.seed,
            };
            mask = (change.change)(&input);
        }
        keep_hidden(mesh, &mut mask);
        let mut mesh = mesh.clone();
        if mask.iter().all(|value| *value == 0.0) {
            mesh.remove_values(Domain::Vertex, names::MASK);
        } else {
            let own = mesh.values_mut::<f32>(Domain::Vertex, names::MASK);
            own.copy_from_slice(&mask);
        }
        mesh
    }
}

impl Action for ChangeMask {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        self.target(ctx).map(drop)
    }

    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let (target, change) = self.target(ctx).ok()?;
        let action = self.clone();
        let sculptor = ctx.session.get::<Sculptor>();
        let topology = sculptor.and_then(|it| it.topology(&target.mesh));
        Some(ctx.tasks.start(move || -> Prepared {
            let topology = topology.unwrap_or_else(|| Arc::new(Topology::new(&target.mesh)));
            let ready = Ready {
                after: Arc::new(action.changed(&target.mesh, &topology, change)),
                before: target.mesh,
                action,
            };
            Box::new(move |session| session.insert(ready))
        }))
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (target, change) = self.target(ctx)?;
        let ready = ctx.session.remove::<Ready>();
        let is_it = |it: &Ready| it.action == self && Arc::ptr_eq(&it.before, &target.mesh);
        let ready = ready.filter(is_it).map(|ready| ready.after);
        let mesh = ready.unwrap_or_else(|| {
            let topology = Topology::new(&target.mesh);
            Arc::new(self.changed(&target.mesh, &topology, change))
        });
        if is_same_sculpture(&mesh, &target.mesh) {
            return Err(ActionError::new(tr("The mask would stay the same")));
        }
        let change = ReplaceMesh {
            path: target.path,
            mesh: Some(mesh),
        };
        ctx.commands.run(tr("Change the mask"), change);
        Ok(())
    }
}

/// Gives back their mask to the vertices that the user does not see.
///
/// # Arguments
///
/// * `mesh` - The mesh, with the mask before.
/// * `mask` - The new one.
fn keep_hidden(mesh: &EditMesh, mask: &mut [f32]) {
    let Some(hidden) = mesh.values::<bool>(Domain::Vertex, names::HIDDEN) else {
        return;
    };
    let values = mask.iter_mut().zip(mask_of(mesh)).zip(hidden);
    for ((value, old), _) in values.filter(|(_, is_hidden)| **is_hidden) {
        *value = old;
    }
}
