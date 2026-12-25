//! Gives a thickness to a surface.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::thickness_directions;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct SolidifyPlugin;

export_plugin!(SolidifyPlugin);

impl LogicPlugin for SolidifyPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("solidify_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Solidify>(registrar);
    }
}

/// A second surface behind the first one, linked to it along the borders.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.solidify")]
pub struct Solidify {
    /// From one surface to the other, in meters.
    pub thickness: f32,
    /// -1 grows on the inside, 1 on the outside, and 0 on both.
    pub offset: f32,
    /// Closes the space between the two surfaces along the borders.
    pub fills_rim: bool,
}

impl Default for Solidify {
    fn default() -> Self {
        Self {
            thickness: 0.01,
            offset: -1.0,
            fills_rim: true,
        }
    }
}

impl Modifier for Solidify {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        if mesh.count(Domain::Face) * 2 > LARGEST {
            return Err(ModifierError::too_large());
        }
        let topology = Topology::new(mesh);
        let directions = thickness_directions(mesh, &topology);
        let mut builder = MeshBuilder::new(mesh);
        // A thickness below zero grows on the other side, but the surface stays outside.
        let [near, far] = [1.0, -1.0]
            .map(|side| self.thickness * (self.offset + side * self.thickness.signum()) / 2.0);
        let count = mesh.count(Domain::Vertex) as u32;
        for distance in [near, far] {
            for (vertex, direction) in (0..).zip(&directions) {
                let place = mesh.position(vertex) + *direction * distance;
                builder.vertex(place, Mix::copy(vertex));
            }
        }
        for (edge, [a, b]) in (0..).zip(mesh.edges()) {
            builder.edge([*a, *b], Mix::copy(edge));
            builder.edge([a + count, b + count], Mix::copy(edge));
        }
        for (index, face) in (0..).zip(mesh.faces()) {
            builder.copy_face(index, |vertex| vertex);
            let corners = face.vertices().zip(face.indices()).rev();
            let corners = corners.map(|(vertex, corner)| (vertex + count, Mix::copy(corner)));
            builder.face(corners, Mix::copy(index));
        }
        for edge in 0..mesh.count(Domain::Edge) as u32 {
            if let ([corner], true) = (topology.edge_corners(edge), self.fills_rim) {
                let next = topology.next(*corner);
                let [a, b] = [*corner, next].map(|corner| mesh.corner_vertex(corner));
                let corners = [
                    (b, next),
                    (a, *corner),
                    (a + count, *corner),
                    (b + count, next),
                ];
                let corners = corners.map(|(vertex, corner)| (vertex, Mix::copy(corner)));
                builder.face(corners, Mix::copy(topology.corner_face(*corner)));
            }
        }
        Ok(builder.finish())
    }
}
