use crate::shape::{Edited, shown_faces};
use edit_mesh_types::{Domain, EditMesh};
use editor_api::WorldView;
use engine_api::{Extensions, SharedExtension, Task, Tasks};
use mesh_tools_types::Selection;
use modeling_editor_types::{OperationEntry, OperationLook, OperationLooks, OperationMenu};
use modeling_types::{OperationKind, Operations};
use serde_json::Value;
use std::sync::Arc;

/// The lines of a menu, with the operation of each one.
pub fn entries(
    extensions: &Extensions,
    menu: &OperationMenu,
) -> Vec<(&'static str, OperationEntry)> {
    let looks = extensions.get::<OperationLooks>();
    let looks = looks.filter_map(|look| look.call(OperationLook::clone));
    let entries = looks.flat_map(|look| {
        let id = look.id();
        look.entries.into_iter().map(move |entry| (id, entry))
    });
    let is_there = |entry: &OperationEntry| entry.menu.is_some_and(|it| it.id == menu.id);
    entries.filter(|(_, entry)| is_there(entry)).collect()
}

/// An operation that is done in the background. It may take a while on a large mesh.
pub struct Running {
    pub label: &'static str,
    /// What it started from.
    mesh: Arc<EditMesh>,
    path: String,
    task: Task<Result<EditMesh, String>>,
}

impl Running {
    /// Does an operation to the faces that the panel shows, with the settings of a menu line.
    pub fn start(
        world: WorldView,
        edited: &Edited,
        id: &str,
        entry: &OperationEntry,
    ) -> Result<Self, String> {
        let missing = || format!("there is no operation {id}");
        let extensions = world.resource::<Extensions>().ok_or_else(missing)?;
        let tasks = world.resource::<Tasks>().ok_or_else(missing)?;
        let mut kinds = extensions.get::<Operations>();
        let has_id = |kind: &dyn OperationKind| kind.descriptor().id == id;
        let kind = kinds.find(|kind| kind.call(has_id) == Some(true));
        let kind = kind.ok_or_else(missing)?.share();
        let (mesh, preset) = (edited.mesh.clone(), entry.preset.clone());
        let apply = move || run(&kind, &mesh, preset);
        Ok(Self {
            label: entry.label,
            mesh: edited.mesh.clone(),
            path: edited.path.clone(),
            task: tasks.start(apply),
        })
    }

    /// `None` until it is done.
    pub fn result(&self) -> Option<Result<EditMesh, String>> {
        Some(self.task.take()?.unwrap_or_else(Err))
    }

    /// Whether the mesh is still the one that it started from.
    pub fn is_for(&self, edited: &Edited) -> bool {
        self.path == edited.path && Arc::ptr_eq(&self.mesh, &edited.mesh)
    }
}

fn run(
    kind: &SharedExtension<dyn OperationKind>,
    mesh: &EditMesh,
    preset: Vec<(&'static str, Value)>,
) -> Result<EditMesh, String> {
    let before = Selection::of(mesh);
    let mut chosen = mesh.clone();
    let faces = shown_faces(mesh);
    Selection::of_faces(mesh, |face| faces.binary_search(&face).is_ok()).write(&mut chosen);
    let done = kind.call(|kind| {
        let mut settings = (kind.descriptor().default_value)()?;
        for (name, value) in preset {
            if let Some(field) = settings.get_mut(name) {
                *field = value;
            }
        }
        let done = kind.apply(&settings, &chosen);
        done.map_err(|error| error.to_string())
    });
    let mut done = done.ok_or("the operation stopped working")??;
    // An operation that cuts the mesh says itself what is selected.
    let domains = [Domain::Vertex, Domain::Edge, Domain::Face];
    if domains.iter().all(|it| done.count(*it) == mesh.count(*it)) {
        before.write(&mut done);
    }
    Ok(done)
}
