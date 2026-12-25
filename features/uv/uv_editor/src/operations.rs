use crate::shape::shown_faces;
use edit_mesh_types::EditMesh;
use editor_api::WorldView;
use engine_api::Extensions;
use mesh_tools_types::Selection;
use modeling_editor_types::{OperationEntry, OperationLook, OperationLooks, OperationMenu};
use modeling_types::{OperationKind, Operations};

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

/// Does an operation to the faces that the panel shows, with the settings of a menu line.
pub fn run(
    world: WorldView,
    mesh: &EditMesh,
    id: &str,
    entry: &OperationEntry,
) -> Result<EditMesh, String> {
    let missing = || format!("there is no operation {id}");
    let extensions = world.resource::<Extensions>().ok_or_else(missing)?;
    let mut kinds = extensions.get::<Operations>();
    let has_id = |kind: &dyn OperationKind| kind.descriptor().id == id;
    let kind = kinds.find(|kind| kind.call(has_id) == Some(true));
    let kind = kind.ok_or_else(missing)?;
    let before = Selection::of(mesh);
    let mut chosen = mesh.clone();
    let faces = shown_faces(mesh);
    Selection::of_faces(mesh, |face| faces.binary_search(&face).is_ok()).write(&mut chosen);
    let done = kind.call(|kind| {
        let mut settings = (kind.descriptor().default_value)()?;
        for (name, value) in &entry.preset {
            if let Some(field) = settings.get_mut(*name) {
                field.clone_from(value);
            }
        }
        let done = kind.apply(&settings, &chosen);
        done.map_err(|error| error.to_string())
    });
    let mut done = done.ok_or_else(missing)??;
    before.write(&mut done);
    Ok(done)
}
