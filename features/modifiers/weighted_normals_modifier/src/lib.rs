//! Makes light see flat faces on a mesh with round edges, by giving more importance to large faces.

use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, Topology};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::{FaceWeight, WeightedNormals};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct WeightedNormalsPlugin;

export_plugin!(WeightedNormalsPlugin);

impl LogicPlugin for WeightedNormalsPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("weighted_normals_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<WeighNormals>(registrar);
    }
}

/// Chooses the direction that light sees around each vertex from the faces that matter most there.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.weighted_normals")]
pub struct WeighNormals {
    /// What makes a face count more.
    pub by: FaceWeight,
    /// How much more it counts than the next smaller one, beside its size. 1 only looks at the sizes.
    pub ratio: f32,
    /// Faces whose sizes are closer than this count the same.
    pub closer_than: f32,
    /// Light still stops at sharp edges and at flat faces.
    pub keeps_sharp: bool,
    /// Looks at the strength that `mesh.set_face_strength` gave to the faces.
    pub uses_strength: bool,
    /// The group of vertices to change. All of them change if it is empty or does not exist.
    pub group: String,
}

impl Default for WeighNormals {
    fn default() -> Self {
        Self {
            by: FaceWeight::Area,
            ratio: 1.0,
            closer_than: 0.01,
            keeps_sharp: false,
            uses_strength: false,
            group: String::new(),
        }
    }
}

impl Modifier for WeighNormals {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let topology = Topology::new(mesh);
        let weighted = WeightedNormals {
            by: self.by,
            ratio: self.ratio,
            closer_than: self.closer_than,
            keeps_sharp: self.keeps_sharp,
            uses_strength: self.uses_strength,
        };
        let normals = weighted.of(mesh, &topology);
        let weights = mesh.weights();
        let group = weights.group(&self.group);
        let is_in = |vertex| group.is_none_or(|group| weights.value(vertex, group) > 0.0);
        let normals = (0..).zip(normals);
        let normals = normals.filter(|(corner, _)| is_in(mesh.corner_vertex(*corner)));
        let mut changed = mesh.clone();
        changed.set_normals(
            &topology,
            normals.map(|(corner, normal)| (corner, Some(normal))),
        );
        Ok(changed)
    }
}
