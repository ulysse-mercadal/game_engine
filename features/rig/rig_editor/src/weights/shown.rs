use super::target::Target;
use editor_api::WorldView;
use editor_api::egui::Pos2;
use glam::{Affine3A, Vec2, Vec3};
use mesh_tools_types::MeshRays;
use rig_types::bend;
use scene_editor_types::Projection;

/// What is this close to the surface is not behind it, as a part of the distance.
const ON_SURFACE: f32 = 1e-3;

/// The vertices of a mesh where the user sees them, once its bones bend it. It stays the same
/// during a stroke.
pub struct Shown {
    vertices: Vec<Seen>,
}

/// A vertex in front of the eye.
struct Seen {
    vertex: u32,
    /// On the screen, in points.
    point: Vec2,
}

/// A vertex that is under a brush.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Below {
    pub vertex: u32,
    /// From 0 in the center of the brush to 1 at its border.
    pub distance: f32,
}

impl Shown {
    /// Looks at a mesh. `None` if it is flat.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `target` - What has the mesh.
    /// * `projection` - Where points are on the screen.
    /// * `skips_hidden` - Leaves out the vertices behind the mesh.
    pub fn new(
        world: WorldView,
        target: &Target,
        projection: &Projection,
        skips_hidden: bool,
    ) -> Option<Self> {
        let (place, moves) = target.pose(world)?;
        let bent = bend(&target.mesh, &moves);
        let surface = skips_hidden.then(|| Surface {
            rays: MeshRays::new(&bent),
            projection,
            to_mesh: place.inverse(),
        });
        let area = projection.area();
        let vertices = (0..)
            .zip(bent.positions())
            .filter_map(|(vertex, position)| {
                let point = projection.point(place.transform_point3(*position))?;
                let is_seen = |surface: &Surface| surface.shows(*position, point);
                let is_kept = area.contains(point) && surface.as_ref().is_none_or(is_seen);
                let point = Vec2::new(point.x, point.y);
                is_kept.then_some(Seen { vertex, point })
            });
        Some(Self {
            vertices: vertices.collect(),
        })
    }

    /// The vertices under a brush.
    ///
    /// # Arguments
    ///
    /// * `center` - Where the brush is on the screen.
    /// * `radius` - Its size, in points.
    pub fn below(&self, center: Vec2, radius: f32) -> Vec<Below> {
        let near = self.vertices.iter().filter_map(|seen| {
            let distance = seen.point.distance(center) / radius;
            let vertex = seen.vertex;
            (distance < 1.0).then_some(Below { vertex, distance })
        });
        near.collect()
    }
}

/// A mesh that hides a part of itself.
struct Surface<'a> {
    rays: MeshRays,
    projection: &'a Projection,
    to_mesh: Affine3A,
}

impl Surface<'_> {
    /// Whether nothing is in front of a place.
    ///
    /// # Arguments
    ///
    /// * `position` - The place, in the space of the mesh.
    /// * `point` - The same on the screen.
    fn shows(&self, position: Vec3, point: Pos2) -> bool {
        let ray = self.projection.ray(point);
        let origin = self.to_mesh.transform_point3(ray.origin);
        let direction = self.to_mesh.transform_vector3(ray.direction);
        let length = direction.length();
        let direction = direction / length;
        let distance = (position - origin).dot(direction);
        let before = ray.start * length..distance * (1.0 - ON_SURFACE);
        self.rays.hit(origin, direction, before).is_none()
    }
}
