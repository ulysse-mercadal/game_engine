//! Repeats a mesh in a line.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST, MeshBuilder, Mix, NearPoints};
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::{Affine3A, Vec3};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct ArrayPlugin;

export_plugin!(ArrayPlugin);

impl LogicPlugin for ArrayPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("array_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Array>(registrar);
    }
}

/// Copies of the mesh, each one placed from the one before. The offsets add up.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.array")]
pub struct Array {
    /// The mesh itself included.
    pub count: u32,
    /// In sizes of the mesh.
    pub relative_offset: Option<Vec3>,
    /// In meters.
    pub constant_offset: Option<Vec3>,
    /// Its place, rotation and scale make each copy follow the one before.
    pub object: Option<Entity>,
    /// Vertices closer than this distance to one of the copy before become one.
    pub merge_distance: Option<f32>,
}

impl Default for Array {
    fn default() -> Self {
        Self {
            count: 2,
            relative_offset: Some(Vec3::X),
            constant_offset: None,
            object: None,
            merge_distance: None,
        }
    }
}

impl Modifier for Array {
    fn objects(&self) -> Vec<Entity> {
        self.object.into_iter().collect()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let count = mesh.count(Domain::Vertex);
        if count
            .max(mesh.count(Domain::Face))
            .saturating_mul(self.count as usize)
            > LARGEST
        {
            return Err(ModifierError::too_large());
        }
        let step = self.step(mesh, places);
        let mut place = Affine3A::IDENTITY;
        let mut builder = MeshBuilder::new(mesh);
        let mut before: Option<NearPoints> = None;
        for _ in 0..self.count.max(1) {
            let mut near = self.merge_distance.map(NearPoints::new);
            let vertices = (0..count as u32).map(|vertex| {
                let position = place.transform_point3(mesh.position(vertex));
                let known = before.as_ref().and_then(|before| before.find(position));
                known.unwrap_or_else(|| builder.vertex(position, Mix::copy(vertex)))
            });
            let vertices: Vec<_> = vertices.collect();
            if let Some(near) = &mut near {
                for vertex in &vertices {
                    near.insert(builder.position(*vertex), *vertex);
                }
            }
            for (edge, ends) in (0..).zip(mesh.edges()) {
                builder.edge(ends.map(|end| vertices[end as usize]), Mix::copy(edge));
            }
            let is_mirrored = place.matrix3.determinant() < 0.0;
            for (index, face) in (0..).zip(mesh.faces()) {
                let corners = face.vertices().zip(face.indices()).rev();
                let corners =
                    corners.map(|(vertex, corner)| (vertices[vertex as usize], Mix::copy(corner)));
                let copy = match is_mirrored {
                    true => builder.face(corners, Mix::copy(index)),
                    false => builder.copy_face(index, |vertex| vertices[vertex as usize]),
                };
                if let Some(copy) = copy {
                    builder.turn_normals(copy, place.matrix3.into());
                }
            }
            before = near;
            place = step * place;
        }
        Ok(builder.finish())
    }
}

impl Array {
    /// The transform that places a copy from the one before. An object that is not
    /// found counts for nothing.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh. Its size counts for the relative offset.
    /// * `places` - Where the other objects are.
    fn step(&self, mesh: &EditMesh, places: &Places) -> Affine3A {
        let positions = mesh.positions().iter().copied();
        let low = positions.clone().reduce(Vec3::min).unwrap_or_default();
        let high = positions.reduce(Vec3::max).unwrap_or_default();
        let relative = self.relative_offset.unwrap_or_default() * (high - low);
        let offset = relative + self.constant_offset.unwrap_or_default();
        let object = self.object.and_then(|object| places.get(object));
        Affine3A::from_translation(offset) * object.unwrap_or_default()
    }
}
