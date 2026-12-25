//! Copies a mesh on the other side of a plane.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST, MeshBuilder, Mix};
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::{Affine3A, Mat3, Vec3};
use mesh_tools_types::swap_groups;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct MirrorPlugin;

export_plugin!(MirrorPlugin);

impl LogicPlugin for MirrorPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("mirror_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Mirror>(registrar);
    }
}

/// The mesh and its reflection.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.mirror")]
pub struct Mirror {
    /// Reflects along X, to the other side of the middle.
    pub x: bool,
    /// Reflects along Y.
    pub y: bool,
    /// Reflects along Z.
    pub z: bool,
    /// The middle is this object instead of the center of the mesh.
    pub object: Option<Entity>,
    /// Vertices closer than this distance to their reflection become one.
    pub merge_distance: Option<f32>,
    /// The reflection of what follows a bone of one side, such as "Hand.L", follows the one of
    /// the other side.
    pub swaps_sides: bool,
}

impl Default for Mirror {
    fn default() -> Self {
        Self {
            x: true,
            y: false,
            z: false,
            object: None,
            merge_distance: Some(0.001),
            swaps_sides: true,
        }
    }
}

impl Modifier for Mirror {
    fn objects(&self) -> Vec<Entity> {
        self.object.into_iter().collect()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let place = self.object.and_then(|object| places.get(object));
        let place = place.unwrap_or_default();
        if !place.inverse().is_finite() {
            return Err(ModifierError::new("the object of the mirror is flat"));
        }
        let axes = [(self.x, Vec3::X), (self.y, Vec3::Y), (self.z, Vec3::Z)];
        let axes = axes.into_iter().filter(|(is_used, _)| *is_used);
        if mesh.count(Domain::Face) << axes.clone().count() > LARGEST {
            return Err(ModifierError::too_large());
        }
        Ok(axes.fold(mesh.clone(), |mesh, (_, axis)| {
            let reflection = Affine3A::from_scale(Vec3::ONE - axis * 2.0);
            let reflection = place * reflection * place.inverse();
            self.reflect(&mesh, reflection)
        }))
    }
}

impl Mirror {
    /// The mesh with its reflection.
    ///
    /// A face whose vertices all become one with their reflection is in the plane. It
    /// is not copied, or it would be there twice. Without `merge_distance`, every face
    /// is copied.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The first half.
    /// * `reflection` - Puts a point on the other side.
    fn reflect(&self, mesh: &EditMesh, reflection: Affine3A) -> EditMesh {
        let reflected = |vertex| reflection.transform_point3(mesh.position(vertex));
        let is_merged = |vertex| {
            let distance = mesh.position(vertex).distance(reflected(vertex));
            self.merge_distance.is_some_and(|merged| distance <= merged)
        };
        let vertices = 0..mesh.count(Domain::Vertex) as u32;
        let mut builder = MeshBuilder::new(mesh);
        for vertex in vertices.clone() {
            let position = match is_merged(vertex) {
                true => mesh.position(vertex).midpoint(reflected(vertex)),
                false => mesh.position(vertex),
            };
            builder.vertex(position, Mix::copy(vertex));
        }
        let others = vertices.map(|vertex| match is_merged(vertex) {
            true => vertex,
            false => builder.vertex(reflected(vertex), Mix::copy(vertex)),
        });
        let others: Vec<_> = others.collect();
        for (edge, ends) in (0..).zip(mesh.edges()) {
            builder.edge(*ends, Mix::copy(edge));
            builder.edge(ends.map(|end| others[end as usize]), Mix::copy(edge));
        }
        let turn = Mat3::from(reflection.matrix3);
        for (index, face) in (0..).zip(mesh.faces()) {
            builder.copy_face(index, |vertex| vertex);
            if face.vertices().all(is_merged) {
                continue;
            }
            let corners = face.vertices().zip(face.indices()).rev();
            let corners = corners.map(|(old, corner)| (others[old as usize], Mix::copy(corner)));
            if let Some(other) = builder.face(corners, Mix::copy(index)) {
                builder.turn_normals(other, turn);
            }
        }
        let count = mesh.count(Domain::Vertex) as u32;
        let mut result = builder.finish();
        if self.swaps_sides {
            swap_groups(&mut result, |vertex| match vertex < count {
                true if is_merged(vertex) => 0.5,
                true => 0.0,
                false => 1.0,
            });
        }
        result
    }
}
