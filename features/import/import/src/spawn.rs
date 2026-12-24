use engine_api::ecs::{ChildOf, Deferred, Entity};
use import_types::{ImportedLight, ImportedNode};
use scene_types::{MeshInstance, Name, Transform};

/// Creates an entity for each node, under `root`. Returns its new children.
pub fn spawn_nodes(
    deferred: &mut Deferred<'_>,
    root: Entity,
    nodes: &[ImportedNode],
) -> Vec<Entity> {
    let mut entities = Vec::with_capacity(nodes.len());
    let mut children = Vec::new();
    for node in nodes {
        // A parent that is not in the list yet is a mistake of the importer.
        let parent = node.parent.and_then(|parent| entities.get(parent));
        let parent = parent.copied().unwrap_or(root);
        let entity = deferred.spawn((Name(node.name.clone()), node.transform, ChildOf(parent)));
        add_content(deferred, entity, node);
        entities.push(entity);
        if parent == root {
            children.push(entity);
        }
    }
    children
}

fn add_content(deferred: &mut Deferred<'_>, entity: Entity, node: &ImportedNode) {
    if let Some(camera) = &node.camera {
        deferred.insert(entity, camera.clone());
    }
    match &node.light {
        Some(ImportedLight::Point(light)) => deferred.insert(entity, light.clone()),
        Some(ImportedLight::Directional(light)) => deferred.insert(entity, light.clone()),
        None => {}
    }
    match node.meshes.as_slice() {
        [mesh] => deferred.insert(entity, mesh.clone()),
        meshes => spawn_parts(deferred, entity, meshes),
    }
}

/// An entity only draws one mesh, so the others go in children.
fn spawn_parts(deferred: &mut Deferred<'_>, entity: Entity, meshes: &[MeshInstance]) {
    for (index, mesh) in meshes.iter().enumerate() {
        let name = Name(format!("Part {}", index + 1));
        deferred.spawn((name, Transform::default(), mesh.clone(), ChildOf(entity)));
    }
}
