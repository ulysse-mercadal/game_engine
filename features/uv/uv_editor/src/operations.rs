use crate::shape::{Edited, shown_faces};
use edit_mesh_types::{Domain, EditMesh};
use editor_api::WorldView;
use engine_api::ecs::Value;
use engine_api::{Extensions, SharedExtension, Task, Tasks};
use mesh_tools_types::Selection;
use modeling_editor_types::{
    LastOperation, OperationEntry, OperationLook, OperationLooks, OperationMenu,
};
use modeling_types::{OperationKind, Operations};
use std::sync::Arc;

/// The lines of a menu, with the operation of each one.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
/// * `menu` - The menu to fill.
pub fn entries(
    extensions: &Extensions,
    menu: &OperationMenu,
) -> Vec<(OperationLook, OperationEntry)> {
    let looks = extensions.get::<OperationLooks>();
    let looks = looks.filter_map(|look| look.call(OperationLook::clone));
    let is_there = |entry: &OperationEntry| entry.menu.is_some_and(|it| it.id == menu.id);
    let entries = looks.flat_map(|look| {
        let entries = look.entries.clone().into_iter().filter(is_there);
        entries.map(move |entry| (look.clone(), entry))
    });
    entries.collect()
}

/// An operation that is done in the background. It may take a while on a large mesh.
pub struct Running {
    pub label: &'static str,
    look: OperationLook,
    /// What it started from.
    mesh: Arc<EditMesh>,
    path: String,
    task: Task<Result<Done, String>>,
}

/// What an operation gave.
pub struct Done {
    settings: Value,
    /// The mesh with the faces that the operation is for selected.
    base: Arc<EditMesh>,
    pub mesh: Arc<EditMesh>,
}

impl Running {
    /// Does an operation to the faces that the panel shows, with the settings of a menu line.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, which has the operations.
    /// * `edited` - The mesh to change.
    /// * `look` - The operation.
    /// * `entry` - The line that the user chose.
    ///
    /// # Errors
    ///
    /// If the plugin of the operation is not there.
    pub fn start(
        world: WorldView,
        edited: &Edited,
        look: OperationLook,
        entry: &OperationEntry,
    ) -> Result<Self, String> {
        let missing = || format!("there is no operation {}", look.id());
        let extensions = world.resource::<Extensions>().ok_or_else(missing)?;
        let tasks = world.resource::<Tasks>().ok_or_else(missing)?;
        let mut kinds = extensions.get::<Operations>();
        let has_id = |kind: &dyn OperationKind| kind.descriptor().id == look.id();
        let kind = kinds.find(|kind| kind.call(has_id) == Some(true));
        let kind = kind.ok_or_else(missing)?.share();
        let (mesh, preset) = (edited.mesh.clone(), entry.preset.clone());
        Ok(Self {
            label: entry.label,
            look,
            mesh: edited.mesh.clone(),
            path: edited.path.clone(),
            task: tasks.start(move || run(&kind, &mesh, preset)),
        })
    }

    /// `None` until it is done.
    pub fn result(&self) -> Option<Result<Done, String>> {
        Some(self.task.take()?.unwrap_or_else(Err))
    }

    /// Whether the mesh is still the one that it started from.
    ///
    /// # Arguments
    ///
    /// * `edited` - The mesh as it is now.
    pub fn is_for(&self, edited: &Edited) -> bool {
        self.path == edited.path && Arc::ptr_eq(&self.mesh, &edited.mesh)
    }

    /// What the panel of settings needs to do it again differently.
    ///
    /// # Arguments
    ///
    /// * `done` - What the operation gave.
    pub fn into_last(self, done: Done) -> LastOperation {
        LastOperation {
            look: self.look,
            label: self.label,
            settings: done.settings,
            base: done.base,
            result: done.mesh,
            path: self.path,
        }
    }
}

/// Does an operation to the faces that the panel shows.
///
/// # Arguments
///
/// * `kind` - The operation.
/// * `mesh` - The mesh to start from.
/// * `preset` - The settings that are not the usual ones, by name.
///
/// # Errors
///
/// If the operation cannot be done to this mesh, or stopped working.
fn run(
    kind: &SharedExtension<dyn OperationKind>,
    mesh: &EditMesh,
    preset: Vec<(&'static str, Value)>,
) -> Result<Done, String> {
    let mut base = mesh.clone();
    let faces = shown_faces(mesh);
    Selection::of_faces(mesh, |face| faces.binary_search(&face).is_ok()).write(&mut base);
    let done = kind.call(|kind| {
        let mut settings = (kind.descriptor().default_value)()?;
        for (name, value) in preset {
            if let Some(field) = settings.get_mut(name) {
                *field = value;
            }
        }
        let done = kind.apply(&settings, &base);
        done.map(|done| (settings, done))
            .map_err(|error| error.to_string())
    });
    let (settings, mut done) = done.ok_or("the operation stopped working")??;
    if has_same_elements(&done, mesh) {
        Selection::of(mesh).write(&mut done);
    }
    Ok(Done {
        settings,
        base: Arc::new(base),
        mesh: Arc::new(done),
    })
}

/// Whether the selection of a mesh makes sense in the other. An operation that cuts the mesh
/// says itself what is selected.
///
/// # Arguments
///
/// * `a` - A mesh.
/// * `b` - The other one.
fn has_same_elements(a: &EditMesh, b: &EditMesh) -> bool {
    let domains = [Domain::Vertex, Domain::Edge, Domain::Face];
    domains.iter().all(|it| a.count(*it) == b.count(*it))
}
