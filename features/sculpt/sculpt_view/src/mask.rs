use crate::over::{Layer, Shader};
use crate::values::MaskValues;
use render_api::wgpu::{
    Buffer, Device, RenderPass, VertexAttribute, VertexBufferLayout, VertexStepMode,
    vertex_attr_array,
};
use scene_render_types::{Batch, VERTEX_BUFFERS};

/// What each vertex has besides those of the scene.
const VALUES: [VertexAttribute; 1] = vertex_attr_array![8 => Float32];

/// Makes what is protected from the brushes darker.
pub struct Mask;

impl Layer for Mask {
    const ID: &str = "sculpt.mask";
    type Place = Buffer;
    type Values = MaskValues;

    fn shader(_: &Device) -> Option<Shader> {
        Some(Shader {
            start: "",
            code: include_str!("mask.wgsl"),
            values: Some(VertexBufferLayout {
                array_stride: size_of::<f32>() as u64,
                step_mode: VertexStepMode::Vertex,
                attributes: &VALUES,
            }),
            layout: None,
        })
    }

    fn set(pass: &mut RenderPass, place: &Buffer, batch: &Batch) -> bool {
        let [vertices, _] = VERTEX_BUFFERS;
        let count = place.size() / size_of::<f32>() as u64;
        pass.set_vertex_buffer(2, place.slice(..));
        count * vertices.array_stride == batch.mesh.vertices.size()
    }
}
