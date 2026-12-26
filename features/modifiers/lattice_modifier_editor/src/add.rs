use crate::COMPONENT;
use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, EditableMesh, ReplaceMesh, StoredMesh};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar, WorldView};
use engine_api::ecs::{ChildOf, Component, Entity};
use engine_api::{Assets, CommandError, Spawn};
use glam::{Affine3A, Vec3};
use modeling_editor_types::{
    InSteps, MenuAction, MenuActions, NewModifier, Steps, WorkOn, apply_operation, find_operation,
    menus, missing,
};
use modeling_types::{ModifiedMeshes, free_path};
use scene_types::{Name, Transform};
use serde_json::json;
use std::sync::Arc;

/// The operation that makes a cage.
pub const MAKE_CAGE: &str = "mesh.make_cage";
/// The thinnest side of a cage, compared to its longest one: nothing can be placed in a flat one.
const THINNEST: f32 = 0.01;

/// Adds the action, with its line in the menu.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    const LABEL: &str = "Put in a soft cage";
    registrar.action(ActionLook::<AddCage>::new(LABEL));
    let line = MenuAction::new(LABEL, &menus::OBJECT, AddCage::default());
    registrar.provide::<MenuActions>(Box::new(line.only_on(WorkOn::Objects)));
}

/// Puts a cage around objects: moving its points deforms all of them at once. It adds an object with
/// the cage, and a modifier `modifier.lattice` to each one. The points are those of the mesh of the
/// cage, in rows along X, then Y, then Z.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "lattice.add_cage")]
pub struct AddCage {
    /// Those to deform, or the selected ones if there is none. They need a mesh that can be edited.
    pub objects: Vec<Entity>,
    /// How many points the cage has along X.
    pub columns: u32,
    /// How many points the cage has along Y.
    pub rows: u32,
    /// How many points the cage has along Z.
    pub layers: u32,
}

impl Default for AddCage {
    fn default() -> Self {
        Self {
            objects: Vec::new(),
            columns: 3,
            rows: 3,
            layers: 3,
        }
    }
}

impl Action for AddCage {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        self.meshes(ctx).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let meshes = self.meshes(ctx)?;
        let kind = find_operation(ctx.world, MAKE_CAGE);
        let gone = || ActionError::new(missing());
        let size = json!({ "columns": self.columns, "rows": self.rows, "layers": self.layers });
        let cage = apply_operation(&kind.ok_or_else(gone)?, &size, &EditMesh::default(), None);
        let name = tr("Cage").to_owned();
        let cage = NewCage {
            path: free_path(ctx.world.resource::<Assets>().as_deref(), &name, &[]),
            mesh: cage.map_err(ActionError::new)?,
            name,
            modifier: tr("Soft cage").to_owned(),
        };
        let change = InSteps {
            objects: Vec::new(),
            change: move |steps: &mut Steps| cage.add(steps, &meshes),
        };
        ctx.commands.run(tr("Put in a soft cage"), change);
        Ok(())
    }
}

/// An object to deform, with its mesh.
type Deformed = (Entity, Arc<EditMesh>);

impl AddCage {
    /// The objects that have a mesh, with it.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the action knows.
    ///
    /// # Errors
    ///
    /// Fails if none has one.
    fn meshes(&self, ctx: &ActionContext) -> Result<Vec<Deformed>, ActionError> {
        let objects = ctx.objects(&self.objects)?.into_iter();
        let meshes = objects.filter_map(|object| {
            let mesh = shown(ctx.world, object)?;
            (!mesh.positions().is_empty()).then_some((object, mesh))
        });
        let meshes: Vec<_> = meshes.collect();
        let text = "The object has no mesh of its own. `mesh.make_editable` gives it one.";
        match meshes.is_empty() {
            true => Err(ActionError::new(tr(text))),
            false => Ok(meshes),
        }
    }
}

/// The mesh of an object as its modifiers make it, or as it is edited if they are not applied yet.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - The object.
fn shown(world: WorldView, object: Entity) -> Option<Arc<EditMesh>> {
    let path = world.get::<EditableMesh>(object)?.path.clone();
    let modified = world.resource::<ModifiedMeshes>();
    let modified = modified.and_then(|meshes| Some(meshes.0.get(&object)?.mesh.clone()));
    modified.or_else(|| {
        Some(
            world
                .resource::<Assets>()?
                .get::<StoredMesh>(&path)?
                .0
                .clone(),
        )
    })
}

/// A cage that is not in the scene yet.
struct NewCage {
    path: String,
    mesh: Arc<EditMesh>,
    name: String,
    /// The name of the modifiers.
    modifier: String,
}

impl NewCage {
    /// Adds it around objects.
    ///
    /// # Arguments
    ///
    /// * `steps` - What makes the changes.
    /// * `objects` - The objects.
    fn add(self, steps: &mut Steps, objects: &[Deformed]) -> Result<(), CommandError> {
        let first = objects.first().map(|(object, _)| *object);
        let alone = first.filter(|_| objects.len() == 1);
        let space = alone.map_or(Affine3A::IDENTITY, |object| steps.place(object));
        let place = Transform::from_affine(&(space * around(steps, objects, space)?));
        let place = place.ok_or_else(|| CommandError::new("the object is flat"))?;
        steps.run(ReplaceMesh {
            path: self.path.clone(),
            mesh: Some(self.mesh),
        })?;
        let cage = Spawn::default().with(&Name(self.name)).with(&place);
        let cage = steps.add(cage.with(&EditableMesh { path: self.path }))?;
        let parent = alone.and_then(|object| steps.world.get::<ChildOf>(object).map(|it| it.0));
        steps.move_below(cage, parent)?;
        for (object, _) in objects {
            let modifier = NewModifier {
                name: self.modifier.clone(),
                component: COMPONENT,
                settings: json!({ "cage": cage }),
            };
            steps.add_modifier(*object, modifier, false)?;
        }
        Ok(())
    }
}

/// Where a cage of one meter has to be to have objects inside.
///
/// # Arguments
///
/// * `steps` - Where they are.
/// * `objects` - The objects.
/// * `space` - Where the cage is straight.
fn around(steps: &Steps, objects: &[Deformed], space: Affine3A) -> Result<Affine3A, CommandError> {
    let to_space = space.inverse();
    if !to_space.is_finite() {
        return Err(CommandError::new("the object is flat"));
    }
    let points = objects.iter().flat_map(|(object, mesh)| {
        let place = to_space * steps.place(*object);
        mesh.positions()
            .iter()
            .map(move |it| place.transform_point3(*it))
    });
    let sides = points.fold(
        [Vec3::INFINITY, Vec3::NEG_INFINITY],
        |[low, high], point| [low.min(point), high.max(point)],
    );
    let [low, high] = sides;
    let size = high - low;
    let least = (size.max_element() * THINNEST).max(THINNEST);
    let center = Affine3A::from_translation(low.midpoint(high));
    Ok(center * Affine3A::from_scale(size.max(Vec3::splat(least))))
}
