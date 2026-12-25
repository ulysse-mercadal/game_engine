//! Turns the edges of a mesh into bars.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::{inset_point, thickness_directions};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct WireframePlugin;

export_plugin!(WireframePlugin);

impl LogicPlugin for WireframePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("wireframe_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Wireframe>(registrar);
    }
}

/// Bars along the edges of the faces.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.wireframe")]
pub struct Wireframe {
    /// The width of the bars, in meters.
    pub thickness: f32,
    /// Leaves out the faces of the mesh, to see through.
    pub replaces: bool,
}

impl Default for Wireframe {
    fn default() -> Self {
        Self {
            thickness: 0.02,
            replaces: true,
        }
    }
}

/// How many faces a bar has for each corner of the mesh, away from its borders.
const BAR_FACES: usize = 3;

impl Modifier for Wireframe {
    /// New vertices go above and below each vertex, then above and below each corner,
    /// inside of its face.
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        if mesh.count(Domain::Corner) * BAR_FACES > LARGEST {
            return Err(ModifierError::too_large());
        }
        let topology = Topology::new(mesh);
        let directions = thickness_directions(mesh, &topology);
        let half = self.thickness.abs() / 2.0;
        let mut builder = MeshBuilder::new(mesh);
        if !self.replaces {
            builder.copy_all(|position| position);
        }
        let mut both = |place, direction, from: &Mix| {
            [half, -half].map(|side| builder.vertex(place + direction * side, from.clone()))
        };
        let outside = (0..)
            .zip(&directions)
            .map(|(vertex, direction)| both(mesh.position(vertex), *direction, &Mix::copy(vertex)));
        let outside: Vec<_> = outside.collect();
        let inside = (0..mesh.count(Domain::Corner) as u32).map(|corner| {
            let vertex = mesh.corner_vertex(corner);
            let place = inset_point(mesh, &topology, corner, half);
            both(place, directions[vertex as usize], &Mix::copy(vertex))
        });
        let inside: Vec<_> = inside.collect();
        for corner in 0..mesh.count(Domain::Corner) as u32 {
            let next = topology.next(corner);
            let outer = [corner, next].map(|it| outside[mesh.corner_vertex(it) as usize]);
            let inner = [corner, next].map(|it| inside[it as usize]);
            let mut bars = vec![
                [outer[0][0], outer[1][0], inner[1][0], inner[0][0]],
                [outer[1][1], outer[0][1], inner[0][1], inner[1][1]],
                [inner[0][0], inner[1][0], inner[1][1], inner[0][1]],
            ];
            if topology.edge_corners(mesh.corner_edge(corner)).len() == 1 {
                bars.push([outer[1][0], outer[0][0], outer[0][1], outer[1][1]]);
            }
            for bar in bars {
                let corners = bar.map(|vertex| (vertex, Mix::copy(corner)));
                builder.face(corners, Mix::copy(topology.corner_face(corner)));
            }
        }
        Ok(builder.finish())
    }
}
