use edit_mesh_types::EditableMesh;
use editor_api::WorldView;
use engine_api::ecs::Entity;
use modeling_types::{MeshInEdit, ModifiedMeshes};
use scene_editor_types::{Mark, ViewMark};
use scene_types::GlobalTransform;

/// Draws the meshes that only have edges, such as cages: nothing else shows them. The object whose
/// mesh the user edits, which is the last selected one, is drawn with its vertices already.
pub struct WireMarks;

impl ViewMark for WireMarks {
    fn marks(&self, world: WorldView, selected: &[Entity]) -> Vec<Mark> {
        let Some(meshes) = world.resource::<ModifiedMeshes>() else {
            return Vec::new();
        };
        let edited = world.resource::<MeshInEdit>();
        let edited = edited.and_then(|edited| edited.0.clone());
        let wires = meshes.0.iter().filter_map(|(entity, modified)| {
            let mesh = &modified.mesh;
            if mesh.faces().len() > 0 || mesh.edges().is_empty() {
                return None;
            }
            let path = world.get::<EditableMesh>(*entity)?.path.clone();
            if edited.as_ref() == Some(&path) && selected.last() == Some(entity) {
                return None;
            }
            let place = world.get::<GlobalTransform>(*entity)?.affine;
            let ends = |ends: &[u32; 2]| ends.map(|end| place.transform_point3(mesh.position(end)));
            Some(Mark {
                entity: *entity,
                color: None,
                lines: mesh.edges().iter().map(ends).collect(),
            })
        });
        wires.collect()
    }
}
