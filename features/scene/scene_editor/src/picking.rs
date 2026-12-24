//! Finds which object is under the mouse.

use editor_api::{Viewpoint, WorldView};
use engine_api::Assets;
use engine_api::ecs::Entity;
use glam::{BVec3, Vec2, Vec3};
use scene_types::{GlobalTransform, Material, Mesh, MeshInstance};

#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub origin: Vec3,
    /// Not always of length 1: distances are counted in lengths of it.
    pub direction: Vec3,
    /// Nothing is hit closer than this distance.
    pub start: f32,
}

impl Ray {
    /// Goes through a point of an image, from (0, 0) at its top left to (1, 1).
    pub fn through(eye: &Viewpoint, point: Vec2, ratio: f32) -> Self {
        let height = (eye.field_of_view / 2.0).tan();
        let x = (point.x * 2.0 - 1.0) * height * ratio;
        let y = (1.0 - point.y * 2.0) * height;
        // The third number is -1, so distances are depths.
        let direction = eye
            .to_eye()
            .inverse()
            .transform_vector3(Vec3::new(x, y, -1.0));
        Self {
            origin: eye.place.translation.into(),
            direction,
            start: eye.near,
        }
    }
}

/// The closest object on the way of a ray.
pub fn pick(world: WorldView, ray: Ray) -> Option<Entity> {
    let assets = world.resource::<Assets>()?;
    let objects = world.query::<(Entity, &MeshInstance, &GlobalTransform)>();
    let hits = objects.iter().filter_map(|(entity, object, place)| {
        let mesh = assets.get::<Mesh>(&object.mesh)?;
        // The length of the direction changes along with the mesh, so that distances
        // are the same for every object.
        let to_mesh = place.affine.inverse();
        let local = Ray {
            origin: to_mesh.transform_point3(ray.origin),
            direction: to_mesh.transform_vector3(ray.direction),
            ..ray
        };
        if !crosses_box(local, mesh.bounds()?) {
            return None;
        }
        let material = assets.get::<Material>(&object.material);
        let both_sides = material.is_some_and(|material| material.double_sided);
        let distance = distance_to_mesh(mesh, local, both_sides)?;
        Some((entity, distance))
    });
    let closest = hits.min_by(|(_, a), (_, b)| a.total_cmp(b));
    closest.map(|(entity, _)| entity)
}

/// Center and radius of a sphere around several objects.
pub fn bounds_of_all(world: WorldView, entities: &[Entity]) -> Option<(Vec3, f32)> {
    let spheres = entities.iter().filter_map(|entity| bounds(world, *entity));
    spheres.reduce(|(center, radius), (other, other_radius)| {
        let distance = center.distance(other);
        if distance + other_radius <= radius {
            return (center, radius);
        }
        if distance + radius <= other_radius {
            return (other, other_radius);
        }
        let both = (distance + radius + other_radius) / 2.0;
        (center.lerp(other, (both - radius) / distance), both)
    })
}

/// Center and radius of a sphere around an object.
pub fn bounds(world: WorldView, entity: Entity) -> Option<(Vec3, f32)> {
    let place = world.get::<GlobalTransform>(entity)?;
    let size = || {
        let instance = world.get::<MeshInstance>(entity)?;
        let assets = world.resource::<Assets>()?;
        let [low, high] = assets.get::<Mesh>(&instance.mesh)?.bounds()?;
        // Each corner takes each of its numbers from one of the two.
        let corners = (0..8).map(|index| {
            let from_high = BVec3::new(index & 1 != 0, index & 2 != 0, index & 4 != 0);
            place
                .affine
                .transform_point3(Vec3::select(from_high, high, low))
        });
        let corners = corners.map(|corner| (corner, corner));
        corners.reduce(|(low, high), (corner, _)| (low.min(corner), high.max(corner)))
    };
    let (center, radius) = match size() {
        Some((low, high)) => (low.midpoint(high), low.distance(high) / 2.0),
        None => (place.position(), 1.0),
    };
    let is_valid = center.is_finite() && radius.is_finite() && radius > 0.0;
    is_valid.then_some((center, radius))
}

/// Whether a ray goes through a box, which is much faster to know than for a mesh.
fn crosses_box(ray: Ray, [low, high]: [Vec3; 2]) -> bool {
    let (mut enter, mut leave) = (ray.start, f32::INFINITY);
    for axis in 0..3 {
        let (origin, direction) = (ray.origin[axis], ray.direction[axis]);
        if direction == 0.0 {
            if origin < low[axis] || origin > high[axis] {
                return false;
            }
            continue;
        }
        let (a, b) = (
            (low[axis] - origin) / direction,
            (high[axis] - origin) / direction,
        );
        enter = enter.max(a.min(b));
        leave = leave.min(a.max(b));
    }
    // Flat boxes are crossed at a single distance, that rounding can miss.
    enter <= leave + leave.abs() * 1e-5
}

fn distance_to_mesh(mesh: &Mesh, ray: Ray, both_sides: bool) -> Option<f32> {
    let vertices = mesh.vertices();
    let corner = |index: u32| Vec3::from(vertices[index as usize].position);
    let triangles = mesh.indices().chunks_exact(3);
    let hits = triangles.filter_map(|triangle| {
        let [a, b, c] = [triangle[0], triangle[1], triangle[2]].map(corner);
        distance_to_triangle([a, b, c], ray, both_sides)
    });
    hits.min_by(f32::total_cmp)
}

/// Möller and Trumbore's method. A triangle seen from behind is not drawn, unless its
/// material has both sides.
fn distance_to_triangle([a, b, c]: [Vec3; 3], ray: Ray, both_sides: bool) -> Option<f32> {
    let (side, other_side) = (b - a, c - a);
    let normal = ray.direction.cross(other_side);
    let scale = side.dot(normal);
    if scale == 0.0 || (scale < 0.0 && !both_sides) {
        return None;
    }
    let from_corner = ray.origin - a;
    let u = from_corner.dot(normal) / scale;
    let across = from_corner.cross(side);
    let v = ray.direction.dot(across) / scale;
    let distance = other_side.dot(across) / scale;
    let is_inside = u >= 0.0 && v >= 0.0 && u + v <= 1.0;
    (is_inside && distance > ray.start).then_some(distance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::ecs::World;
    use glam::{Affine3A, Quat};

    const FORWARD: Ray = Ray {
        origin: Vec3::ZERO,
        direction: Vec3::NEG_Z,
        start: 0.1,
    };

    fn world() -> World {
        let mut world = World::new();
        let mut assets = Assets::default();
        assets.insert("cube", Mesh::cuboid(Vec3::ONE));
        world.insert_resource(assets);
        world
    }

    fn cube(world: &mut World, affine: Affine3A) -> Entity {
        let object = MeshInstance {
            mesh: "cube".to_owned(),
            ..MeshInstance::default()
        };
        world.spawn((object, GlobalTransform { affine })).unwrap()
    }

    #[test]
    fn the_closest_object_is_picked_whatever_its_scale() {
        let mut world = world();
        let small = Affine3A::from_scale_rotation_translation(
            Vec3::splat(0.1),
            Quat::from_rotation_y(0.5),
            Vec3::NEG_Z * 2.0,
        );
        let big = Affine3A::from_scale_rotation_translation(
            Vec3::splat(10.0),
            Quat::IDENTITY,
            Vec3::NEG_Z * 9.0,
        );
        cube(&mut world, big);
        let small = cube(&mut world, small);
        assert_eq!(pick(WorldView::new(&world), FORWARD), Some(small));
    }

    #[test]
    fn what_is_behind_or_beside_is_not_picked() {
        let mut world = world();
        cube(&mut world, Affine3A::from_translation(Vec3::Z * 3.0));
        cube(
            &mut world,
            Affine3A::from_translation(Vec3::new(2.0, 0.0, -3.0)),
        );
        assert_eq!(pick(WorldView::new(&world), FORWARD), None);
    }

    #[test]
    fn what_is_not_drawn_is_not_picked() {
        // The eye is inside the first one, and the second one is too close.
        let mut world = world();
        cube(&mut world, Affine3A::from_scale(Vec3::splat(20.0)));
        cube(&mut world, Affine3A::from_scale(Vec3::splat(0.05)));
        let far = cube(&mut world, Affine3A::from_translation(Vec3::NEG_Z * 3.0));
        assert_eq!(pick(WorldView::new(&world), FORWARD), Some(far));
    }

    #[test]
    fn a_ray_goes_through_the_corner_of_the_image() {
        let eye = Viewpoint {
            // The scale does not change the image.
            place: Affine3A::from_scale_rotation_translation(
                Vec3::new(3.0, 1.0, 1.0),
                Quat::IDENTITY,
                Vec3::X,
            ),
            field_of_view: std::f32::consts::FRAC_PI_2,
            near: 0.1,
        };
        let ray = Ray::through(&eye, Vec2::ZERO, 2.0);
        assert_eq!(ray.origin, Vec3::X);
        assert!(ray.direction.distance(Vec3::new(-2.0, 1.0, -1.0)) < 1e-5);
    }
}
