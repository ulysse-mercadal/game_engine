use engine_api::Assets;
use engine_api::ecs::{Definition, Resource};
use render_api::wgpu::util::{BufferInitDescriptor, DeviceExt};
use render_api::wgpu::{Buffer, BufferUsages, Device};
use render_api::{ExtractContext, Extractor, RenderError};
use scene_types::{DrawnMeshes, Mesh, MeshInstance};
use std::collections::HashMap;

/// The sides of the triangles of each mesh, by origin of the asset.
///
/// OpenGL cannot draw the sides of triangles on its own, so they are sent as lines.
#[derive(Resource, Default)]
#[resource(id = "debug_view.edges")]
pub struct SceneEdges(pub HashMap<u64, Edges>);

pub struct Edges {
    /// Holds `u32`, two for each line. They are places in the vertices of the mesh.
    pub indices: Buffer,
    pub index_count: u32,
}

pub struct ExtractEdges;

impl Extractor for ExtractEdges {
    fn provides(&self) -> Definition {
        Definition::resource::<SceneEdges>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let assets = ctx.world.resource::<Assets>();
        let assets = assets.ok_or_else(|| RenderError::new("the world has no assets"))?;
        let mut old = ctx.inputs.remove::<SceneEdges>().unwrap_or_default().0;
        let mut used = HashMap::new();
        let instances = ctx.world.query::<&MeshInstance>();
        let computed = ctx.world.query::<&DrawnMeshes>();
        let computed = computed.iter().flat_map(|meshes| &meshes.0);
        for object in instances.iter().chain(computed) {
            let name = &object.mesh;
            let mesh = assets.get::<Mesh>(name);
            let Some((mesh, origin)) = mesh.zip(assets.origin::<Mesh>(name)) else {
                continue;
            };
            if used.contains_key(&origin) {
                continue;
            }
            let edges = old.remove(&origin).or_else(|| upload(ctx.device, mesh));
            used.extend(edges.map(|edges| (origin, edges)));
        }
        ctx.inputs.insert(SceneEdges(used));
        Ok(())
    }
}

/// Sends the edges of a mesh. `None` if there is nothing to draw, or too much for the
/// card.
///
/// # Arguments
///
/// * `device` - The device.
/// * `mesh` - The mesh.
fn upload(device: &Device, mesh: &Mesh) -> Option<Edges> {
    let edges = edges(mesh.indices());
    let contents = bytemuck::cast_slice(&edges);
    let largest = device.limits().max_buffer_size;
    if edges.is_empty() || size_of_val(contents) as u64 > largest {
        return None;
    }
    Some(Edges {
        indices: device.create_buffer_init(&BufferInitDescriptor {
            label: Some("edges"),
            contents,
            usage: BufferUsages::INDEX,
        }),
        index_count: edges.len() as u32 * 2,
    })
}

/// Each side once, even if two triangles share it.
///
/// # Arguments
///
/// * `triangles` - Indices of the vertices, three for each triangle.
fn edges(triangles: &[u32]) -> Vec<[u32; 2]> {
    let sides = triangles
        .chunks_exact(3)
        .flat_map(|corners| [(0, 1), (1, 2), (2, 0)].map(|(a, b)| [corners[a], corners[b]]));
    let sorted = sides.map(|[a, b]| [a.min(b), a.max(b)]);
    let mut sorted: Vec<_> = sorted.collect();
    sorted.sort_unstable();
    sorted.dedup();
    sorted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_side_is_drawn_once() {
        let square = [0, 1, 2, 0, 2, 3];
        let expected = [[0, 1], [0, 2], [0, 3], [1, 2], [2, 3]];
        assert_eq!(edges(&square), expected);
    }
}
