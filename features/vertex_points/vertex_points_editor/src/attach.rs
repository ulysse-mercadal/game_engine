use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar};
use engine_api::ecs::{ChildOf, Component, Entity};
use engine_api::{CommandError, Spawn};
use mesh_tools_types::{Nearest, Selection};
use modeling_editor_types::{InSteps, MenuAction, MenuActions, MeshToChange, Steps, WorkOn, menus};
use modeling_types::ModifiedMeshes;
use scene_editor_types::ancestors;
use scene_types::{Name, Transform};
use vertex_points_types::VertexPoint;

/// Adds the action, with its line in the menu.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    const LABEL: &str = "Attach objects to the vertices";
    registrar.action(ActionLook::<AttachToVertices>::new(LABEL));
    let line = MenuAction::new(LABEL, &menus::VERTEX, AttachToVertices::default()).at(52);
    let line = line.shortcut(KeyboardShortcut::new(Modifiers::COMMAND, Key::P));
    registrar.provide::<MenuActions>(Box::new(line.only_on(WorkOn::Mesh)));
}

/// Makes objects follow one or three vertices of a mesh, even when its modifiers move them. If the
/// modifiers add or remove vertices, the objects follow the closest ones of the result. It adds a
/// point to the mesh, with the component `vertex_points.point`, and puts the objects inside. With three
/// vertices, the objects turn too.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.attach_objects")]
pub struct AttachToVertices {
    /// What has the mesh, or the last selected object.
    pub mesh: Option<Entity>,
    /// Those to attach, or the other selected ones if there is none.
    pub objects: Vec<Entity>,
    /// The numbers of the vertices, or the selected ones if there is none.
    pub vertices: Vec<u32>,
}

impl Action for AttachToVertices {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        self.found(ctx).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let found = self.found(ctx)?;
        let mesh = found.mesh;
        let change = move |steps: &mut Steps| found.attach(steps);
        let objects = vec![mesh];
        let change = InSteps { objects, change };
        ctx.commands
            .run(tr("Attach objects to the vertices"), change);
        Ok(())
    }
}

impl AttachToVertices {
    /// Finds what to attach, and where.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the action knows.
    ///
    /// # Errors
    ///
    /// Fails if there is not one or three vertices, or no object, or if the mesh is below
    /// one of them.
    fn found(&self, ctx: &ActionContext) -> Result<Found, ActionError> {
        let target = MeshToChange::of(ctx, self.mesh)?;
        let vertices = match self.vertices.is_empty() {
            true => selected(&target),
            false => self.vertices.clone(),
        };
        if ![1, 3].contains(&vertices.len()) {
            return Err(ActionError::new(tr("Select one or three vertices")));
        }
        let mut objects = ctx.objects(&self.objects)?;
        objects.retain(|object| *object != target.object);
        if objects.is_empty() {
            return Err(ActionError::new(tr("Select the objects to attach too")));
        }
        if ancestors(ctx.world, target.object).any(|above| objects.contains(&above)) {
            return Err(ActionError::new(tr("An object cannot go below itself")));
        }
        let meshes = ctx.world.resource::<ModifiedMeshes>();
        let shown = meshes.and_then(|meshes| Some(meshes.0.get(&target.object)?.mesh.clone()));
        let not_ready = || ActionError::new(tr("The mesh is not ready yet"));
        let shown = shown.ok_or_else(not_ready)?;
        let vertices = vertices.into_iter();
        let vertices = vertices.map(|vertex| shown_vertex(&target.mesh, &shown, vertex));
        let point = VertexPoint {
            vertices: vertices.collect::<Result<_, _>>()?,
        };
        Ok(Found {
            mesh: target.object,
            place: point.place(&shown).ok_or_else(not_ready)?,
            point,
            name: tr("Point").to_owned(),
            objects,
        })
    }
}

/// The number of a vertex once the modifiers are applied. If they add or remove vertices, it is the closest
/// one.
///
/// # Arguments
///
/// * `edited` - The mesh without the modifiers.
/// * `shown` - The one with them.
/// * `vertex` - The vertex of the first one.
///
/// # Errors
///
/// Fails if there is no such vertex.
fn shown_vertex(edited: &EditMesh, shown: &EditMesh, vertex: u32) -> Result<u32, ActionError> {
    let place = edited.positions().get(vertex as usize).copied();
    let missing = || ActionError::new(tr("The mesh does not have this element"));
    let place = place.ok_or_else(missing)?;
    if edited.positions().len() == shown.positions().len() {
        return Ok(vertex);
    }
    let points = shown.positions().iter().copied().zip(0..);
    let closest = Nearest::new(points.collect()).find(place, f32::MAX.sqrt());
    closest.ok_or_else(missing)
}

/// The numbers of the selected vertices.
///
/// # Arguments
///
/// * `target` - What has the mesh.
fn selected(target: &MeshToChange) -> Vec<u32> {
    let selection = Selection::of(&target.mesh);
    selection.elements(Domain::Vertex).collect()
}

/// Objects to attach to a mesh.
struct Found {
    mesh: Entity,
    point: VertexPoint,
    /// Where the point is, in the mesh.
    place: Transform,
    /// What the point is called.
    name: String,
    objects: Vec<Entity>,
}

impl Found {
    /// Changes the scene.
    ///
    /// # Arguments
    ///
    /// * `steps` - What makes the changes.
    fn attach(self, steps: &mut Steps) -> Result<(), CommandError> {
        let point = Spawn::default()
            .with(&Name(self.name))
            .with(&self.place)
            .with(&self.point)
            .with(&ChildOf(self.mesh));
        let point = steps.add(point)?;
        for object in self.objects {
            steps.move_below(object, Some(point))?;
        }
        Ok(())
    }
}
