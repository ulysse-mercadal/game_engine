use crate::targets::{users, with_mesh};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, names};
use editor_api::ui_kit::tr;
use editor_api::{
    Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook, WorldView,
};
use engine_api::ecs::{ChildOf, Component, Entity};
use engine_api::{CommandError, DespawnAll, SetComponent};
use mesh_tools_types::sharp_edges;
use modeling_editor_types::{InSteps, NewModifier, Steps};
use serde_json::json;
use std::collections::HashSet;

/// Adds the tool.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let angle = FieldLook::new("angle", "Angle")
        .unit("°")
        .limits(0.0, 180.0);
    let follows = FieldLook::new("follows_shape", FOLLOWS);
    registrar.action(
        ActionLook::<ShadeObjects>::new("Shade")
            .field(angle)
            .field(follows),
    );
}

/// How light goes from one face to the next one.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Shading {
    /// Smoothly everywhere, except at the edges that are marked as sharp.
    #[default]
    Smooth,
    /// Smoothly, except where the surface turns more than the angle. The other marks of sharp edges
    /// go away.
    SmoothByAngle,
    /// Each face looks flat.
    Flat,
}

impl Shading {
    /// How light goes over a mesh. `None` if only some of its faces are smooth.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn of(mesh: &EditMesh) -> Option<Self> {
        let marks = |domain, name| {
            let marks = mesh.values::<bool>(domain, name);
            marks.map(|marks| (marks.contains(&true), marks.contains(&false)))
        };
        let has_sharp = marks(Domain::Edge, names::SHARP).is_some_and(|(is_some, _)| is_some);
        match marks(Domain::Face, names::SMOOTH) {
            None | Some((false, _)) => Some(Self::Flat),
            Some((true, true)) => None,
            Some((true, false)) if has_sharp => Some(Self::SmoothByAngle),
            Some((true, false)) => Some(Self::Smooth),
        }
    }
}

/// Changes how light goes over the whole mesh of objects, and of the others that have the same mesh.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "mesh.shade_objects")]
pub struct ShadeObjects {
    /// Those to change, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// How light goes from one face to the next one.
    pub shading: Shading,
    /// The smallest angle of a sharp edge, in degrees.
    pub angle: f32,
    /// Looks for the sharp edges again each time the shape changes, with the modifier `modifier.smooth_by_angle`. It
    /// is only for smoothing by angle.
    pub follows_shape: bool,
}

impl Default for ShadeObjects {
    fn default() -> Self {
        Self {
            objects: Vec::new(),
            shading: Shading::default(),
            angle: USUAL_ANGLE,
            follows_shape: false,
        }
    }
}

impl Action for ShadeObjects {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        with_mesh(ctx, &self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let objects = ctx.objects(&self.objects)?;
        let changed = with_mesh(ctx, &self.objects)?;
        let change = move |steps: &mut Steps| {
            let mut done = HashSet::new();
            for object in changed {
                let path = steps.mesh(object)?.path;
                if done.insert(path) {
                    self.shade(steps, object)?;
                }
            }
            Ok(())
        };
        ctx.commands.run(tr("Shade"), InSteps { objects, change });
        Ok(())
    }
}

impl ShadeObjects {
    /// Changes how light goes over an object, and over the others that have the same mesh.
    ///
    /// # Arguments
    ///
    /// * `steps` - What makes the changes.
    /// * `object` - The object.
    fn shade(&self, steps: &mut Steps, object: Entity) -> Result<(), CommandError> {
        let stored = steps.mesh(object)?;
        let shaded = self.shaded(&stored.mesh);
        if !shaded.looks_like(&stored.mesh) {
            steps.replace(&stored.path, shaded)?;
        }
        let mut users = users(steps.world, &stored.path).into_iter();
        users.try_for_each(|user| self.change_modifier(steps, user))
    }

    /// The mesh with this light.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn shaded(&self, mesh: &EditMesh) -> EditMesh {
        let mut shaded = mesh.clone();
        shaded.keep_normals(|shaded| {
            let smooth = shaded.values_mut::<bool>(Domain::Face, names::SMOOTH);
            smooth.fill(self.shading != Shading::Flat);
            if self.shading == Shading::SmoothByAngle {
                let sharp = match self.follows_shape {
                    true => vec![false; mesh.count(Domain::Edge)],
                    false => sharp_edges(mesh, self.angle.to_radians()),
                };
                let marks = shaded.values_mut::<bool>(Domain::Edge, names::SHARP);
                marks.copy_from_slice(&sharp);
            }
        });
        shaded
    }

    /// Gives the modifier to an object, or takes it back.
    ///
    /// # Arguments
    ///
    /// * `steps` - What makes the changes.
    /// * `object` - The object.
    fn change_modifier(&self, steps: &mut Steps, object: Entity) -> Result<(), CommandError> {
        let known = modifier(WorldView::new(steps.world), object);
        let is_wanted = self.follows_shape && self.shading == Shading::SmoothByAngle;
        let settings = json!({ "angle": self.angle.to_radians() });
        match known {
            Some(known) if is_wanted => {
                steps.run(SetComponent {
                    entity: known,
                    component: MODIFIER.to_owned(),
                    value: settings,
                })?;
            }
            Some(known) => {
                steps.run(DespawnAll(vec![known]))?;
            }
            None if is_wanted => {
                let modifier = NewModifier {
                    name: tr("Smooth by angle").to_owned(),
                    component: MODIFIER,
                    settings,
                };
                steps.add_modifier(object, modifier, false)?;
            }
            None => {}
        }
        Ok(())
    }
}

/// What the user reads for the choice to look for the sharp edges again.
pub const FOLLOWS: &str = "Redo when the shape changes";

/// The component of the modifier that looks for the sharp edges.
pub const MODIFIER: &str = "modifier.smooth_by_angle";

/// The smallest angle of a sharp edge until the user chooses another one, in degrees.
pub const USUAL_ANGLE: f32 = 30.0;

/// The modifier of an object that looks for its sharp edges. `None` if it has none.
///
/// # Arguments
///
/// * `world` - Where the object is.
/// * `object` - The object.
pub fn modifier(world: WorldView, object: Entity) -> Option<Entity> {
    let mut children = world.sources::<ChildOf>(object).iter().copied();
    children.find(|child| world.components_of(*child).contains(&MODIFIER))
}
