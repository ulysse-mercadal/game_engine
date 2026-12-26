//! Projects an image on a mesh from other objects.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::{Affine3A, Vec2, Vec3};
use mesh_tools_types::uv_map;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct UvProjectPlugin;

export_plugin!(UvProjectPlugin);

impl LogicPlugin for UvProjectPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("uv_project_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<UvProject>(registrar);
    }
}

/// Projects an image on a mesh from other objects, like slides on a wall. They look along their -Z axis,
/// as cameras do.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.uv_project")]
pub struct UvProject {
    /// The objects that project the image. Each face takes the one that it looks at the most.
    pub projectors: Vec<Entity>,
    /// The texture coordinates to change. If it is empty, they are the ones that are drawn.
    pub map: String,
    /// How wide the light opens from top to bottom, in radians, like the field of view of a camera. The
    /// image keeps the same size at any distance without it.
    pub angle: Option<f32>,
    /// The size of the image: in the space of the projector without an angle, or compared to what it lights.
    pub size: Vec2,
    /// How wide the image is compared to its height.
    pub ratio: f32,
}

impl Default for UvProject {
    fn default() -> Self {
        Self {
            projectors: Vec::new(),
            map: String::new(),
            angle: None,
            size: Vec2::ONE,
            ratio: 1.0,
        }
    }
}

/// The smallest size and depth that the image is divided by.
const LEAST: f32 = 1e-6;

impl Modifier for UvProject {
    fn objects(&self) -> Vec<Entity> {
        self.projectors.clone()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let projectors = self.projectors.iter();
        let projectors = projectors.filter_map(|object| Projector::new(places.get(*object)?));
        let projectors: Vec<_> = projectors.collect();
        if projectors.is_empty() {
            return Ok(mesh.clone());
        }
        let mut projected = mesh.clone();
        let uvs = projected.values_mut::<Vec2>(Domain::Corner, &uv_map(mesh, &self.map));
        for (index, face) in (0..).zip(mesh.faces()) {
            let normal = mesh.face_normal(index);
            let facing = |projector: &&Projector| projector.towards.dot(normal);
            let best = projectors.iter().rev();
            let Some(best) = best.max_by(|one, other| facing(one).total_cmp(&facing(other))) else {
                continue;
            };
            for (corner, vertex) in face.indices().zip(face.vertices()) {
                let place = best.to_projector.transform_point3(mesh.position(vertex));
                uvs[corner as usize] = self.uv(place);
            }
        }
        Ok(projected)
    }
}

impl UvProject {
    /// The part of the image that is on a place.
    ///
    /// # Arguments
    ///
    /// * `place` - The place, as the projector sees it.
    fn uv(&self, place: Vec3) -> Vec2 {
        let size = self.size * Vec2::new(self.ratio, 1.0);
        let size = Vec2::select(
            size.abs().cmpge(Vec2::splat(LEAST)),
            size,
            Vec2::splat(LEAST),
        );
        let depth = self.angle.map_or(1.0, |angle| {
            let depth = (-place.z).max(LEAST);
            depth * (angle / 2.0).tan().max(LEAST) * 2.0
        });
        let from_center = place.truncate() / depth / size;
        Vec2::new(0.5 + from_center.x, 0.5 - from_center.y)
    }
}

/// An object that projects the image, for the mesh.
struct Projector {
    to_projector: Affine3A,
    /// From the mesh to the object.
    towards: Vec3,
}

impl Projector {
    /// A projector. `None` if it is flat.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is in the mesh.
    fn new(place: Affine3A) -> Option<Self> {
        let to_projector = place.inverse();
        to_projector.is_finite().then(|| Self {
            to_projector,
            towards: place.transform_vector3(Vec3::Z).normalize_or_zero(),
        })
    }
}
