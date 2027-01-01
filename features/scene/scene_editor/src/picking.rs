//! Finds which object is under the mouse.

use editor_api::WorldView;
use engine_api::ecs::{ChildOf, Entity};
use engine_api::{Assets, Extensions};
use glam::{BVec3, Vec3};
use scene_editor_types::{MeshShapes, Ray};
use scene_types::{
    DrawnMeshes, GlobalTransform, Hidden, Layers, LeftOut, Material, Mesh, MeshInstance,
};

/// The objects that a view shows, besides those that are hidden in the scene.
#[derive(Clone, Default)]
pub struct Seen {
    /// The names of the layers. Empty for all of them.
    pub layers: Vec<String>,
    /// Those that it does not show.
    pub left_out: LeftOut,
}

/// The closest object on the way of a ray.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `extensions` - What the plugins bring to the editor.
/// * `seen` - What the view shows.
/// * `ray` - The ray.
pub fn pick(world: WorldView, extensions: &Extensions, seen: &Seen, ray: Ray) -> Option<Entity> {
    hit(world, extensions, seen, ray).map(|(entity, _)| entity)
}

/// The closest object on the way of a ray, with its distance.
///
/// The ray is moved into the space of each mesh. Its direction does not get a length of 1
/// again there, so that distances are the same for every object.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `extensions` - What the plugins bring to the editor.
/// * `seen` - What the view shows.
/// * `ray` - The ray.
pub fn hit(
    world: WorldView,
    extensions: &Extensions,
    seen: &Seen,
    ray: Ray,
) -> Option<(Entity, f32)> {
    let assets = world.resource::<Assets>()?;
    let instances = world.query::<(Entity, &MeshInstance, &GlobalTransform)>();
    let computed = world.query::<(Entity, &DrawnMeshes, &GlobalTransform)>();
    let computed = computed.iter().flat_map(|(entity, meshes, place)| {
        let meshes = meshes.0.iter();
        meshes.map(move |mesh| (entity, mesh, place))
    });
    let children = |it| world.sources::<ChildOf>(it);
    let hidden = Hidden::spread(&world.query(), children);
    let known = Layers::new(&world.query(), children);
    let shown = known.mask(&seen.layers);
    let is_hidden = |it: Entity| hidden.contains(&it) || seen.left_out.0.contains(&it);
    let is_visible = |it: Entity| !is_hidden(it) && known.of(it) & shown != 0;
    let visible = instances
        .iter()
        .chain(computed)
        .filter(|(it, ..)| is_visible(*it));
    let hits = visible.filter_map(|(entity, object, place)| {
        let mesh = assets.get::<Mesh>(&object.mesh)?;
        let to_mesh = place.affine.inverse();
        let local = Ray {
            origin: to_mesh.transform_point3(ray.origin),
            direction: to_mesh.transform_vector3(ray.direction),
            ..ray
        };
        let corners = corners(world, extensions, entity, &object.mesh, mesh)?;
        if !crosses_box(local, corners) {
            return None;
        }
        let shape = shape(world, extensions, entity, &object.mesh, mesh);
        let mesh = shape.as_ref().unwrap_or(mesh);
        let material = assets.get::<Material>(&object.material);
        let both_sides = material.is_some_and(|material| material.double_sided);
        let distance = distance_to_mesh(mesh, local, both_sides)?;
        Some((entity, distance))
    });
    hits.min_by(|(_, a), (_, b)| a.total_cmp(b))
}

/// The objects with something that the view draws, except those that are hidden.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `left_out` - Those that the view does not show.
pub fn all_drawn(world: WorldView, left_out: &LeftOut) -> Vec<Entity> {
    let hidden = Hidden::spread(&world.query(), |it| world.sources::<ChildOf>(it));
    let instances = world.query::<(Entity, &MeshInstance)>();
    let computed = world.query::<(Entity, &DrawnMeshes)>();
    let instances = instances.iter().map(|(entity, _)| entity);
    let drawn = instances.chain(computed.iter().map(|(entity, _)| entity));
    let is_hidden = |it: &Entity| hidden.contains(it) || left_out.0.contains(it);
    drawn.filter(|it| !is_hidden(it)).collect()
}

/// The center and the radius of a sphere around several objects. `None` if none of them has
/// one, see [`bounds`].
///
/// # Arguments
///
/// * `world` - The scene.
/// * `extensions` - What the plugins bring to the editor.
/// * `entities` - The objects.
pub fn bounds_of_all(
    world: WorldView,
    extensions: &Extensions,
    entities: &[Entity],
) -> Option<(Vec3, f32)> {
    let spheres = entities
        .iter()
        .filter_map(|entity| bounds(world, extensions, *entity));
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

/// The center and the radius of a sphere around an object. `None` if it has no place, or if
/// its size is 0 or not finite.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `extensions` - What the plugins bring to the editor.
/// * `entity` - The object.
pub fn bounds(world: WorldView, extensions: &Extensions, entity: Entity) -> Option<(Vec3, f32)> {
    let place = world.get::<GlobalTransform>(entity)?;
    let size = || {
        let assets = world.resource::<Assets>()?;
        let instance = world.get::<MeshInstance>(entity);
        let computed = world.get::<DrawnMeshes>(entity);
        let computed = computed.iter().flat_map(|meshes| &meshes.0);
        let meshes = instance.as_deref().into_iter().chain(computed);
        let boxes = meshes.filter_map(|it| {
            let mesh = assets.get::<Mesh>(&it.mesh)?;
            corners(world, extensions, entity, &it.mesh, mesh)
        });
        let [low, high] = boxes.reduce(|[low, high], [a, b]| [low.min(a), high.max(b)])?;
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

/// The corners of the box around a mesh of an object, which a plugin may bend.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `extensions` - What the plugins bring to the editor.
/// * `entity` - The object.
/// * `name` - The asset of the mesh, since an object can have several.
/// * `mesh` - What this asset is.
fn corners(
    world: WorldView,
    extensions: &Extensions,
    entity: Entity,
    name: &str,
    mesh: &Mesh,
) -> Option<[Vec3; 2]> {
    let shapes = extensions.get::<MeshShapes>();
    let mut bent = shapes.filter_map(|it| it.call(|it| it.bounds(world, entity, name, mesh))?);
    bent.next().or_else(|| mesh.bounds())
}

/// The mesh as a plugin bends it. `None` if no plugin does.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `extensions` - What the plugins bring to the editor.
/// * `entity` - The object.
/// * `name` - The asset of the mesh, since an object can have several.
/// * `mesh` - What this asset is.
fn shape(
    world: WorldView,
    extensions: &Extensions,
    entity: Entity,
    name: &str,
    mesh: &Mesh,
) -> Option<Mesh> {
    let mut shapes = extensions.get::<MeshShapes>();
    shapes.find_map(|it| it.call(|it| it.shape(world, entity, name, mesh))?)
}

/// Whether a ray goes through a box, which is much faster to know than for a mesh.
///
/// Flat boxes are crossed at a single distance, that rounding can miss: a small error
/// is allowed.
///
/// # Arguments
///
/// * `ray` - The ray.
/// * `low` - The corner of the box with the smallest numbers.
/// * `high` - The one with the largest.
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
    enter <= leave + leave.abs() * 1e-5
}

/// How far a ray meets a mesh. `None` if it does not.
///
/// # Arguments
///
/// * `mesh` - The mesh, as it is drawn.
/// * `ray` - The ray.
/// * `both_sides` - Whether triangles are also seen from behind.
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

/// How far a ray meets a triangle, with the method of Möller and Trumbore. `None` if it
/// does not. A triangle seen from behind is not drawn, unless its material has both
/// sides.
///
/// # Arguments
///
/// * `a` - A corner.
/// * `b` - Another one.
/// * `c` - The last one.
/// * `ray` - The ray.
/// * `both_sides` - Whether it is also seen from behind.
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
    use editor_api::{Lens, Viewpoint};
    use engine_api::ecs::{Inactive, World};
    use glam::{Affine3A, Quat, Vec2};
    use scene_types::Layer;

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

    /// Adds a cube to the scene.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `affine` - Its place.
    fn cube(world: &mut World, affine: Affine3A) -> Entity {
        let object = MeshInstance {
            mesh: "cube".to_owned(),
            ..MeshInstance::default()
        };
        world.spawn((object, GlobalTransform { affine })).unwrap()
    }

    /// What is ahead of the eye.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    fn pick_ahead(world: &World) -> Option<Entity> {
        pick(
            WorldView::new(world),
            &Extensions::default(),
            &Seen::default(),
            FORWARD,
        )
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
        assert_eq!(pick_ahead(&world), Some(small));
    }

    #[test]
    fn an_object_with_computed_meshes_is_picked() {
        let mut world = world();
        let mesh = |mesh: &str| MeshInstance {
            mesh: mesh.to_owned(),
            ..MeshInstance::default()
        };
        let affine = Affine3A::from_translation(Vec3::NEG_Z * 2.0);
        let meshes = DrawnMeshes(vec![mesh("nothing"), mesh("cube")]);
        let object = world.spawn((meshes, GlobalTransform { affine })).unwrap();
        let view = WorldView::new(&world);
        assert_eq!(pick_ahead(&world), Some(object));
        let (center, radius) = bounds(view, &Extensions::default(), object).unwrap();
        assert_eq!(center, Vec3::NEG_Z * 2.0);
        assert!((radius - 0.75_f32.sqrt()).abs() < 1e-5);
    }

    #[test]
    fn what_is_behind_or_beside_is_not_picked() {
        let mut world = world();
        cube(&mut world, Affine3A::from_translation(Vec3::Z * 3.0));
        cube(
            &mut world,
            Affine3A::from_translation(Vec3::new(2.0, 0.0, -3.0)),
        );
        assert_eq!(pick_ahead(&world), None);
    }

    /// The eye is inside the first cube, and the second one is too close.
    #[test]
    fn what_is_not_drawn_is_not_picked() {
        let mut world = world();
        cube(&mut world, Affine3A::from_scale(Vec3::splat(20.0)));
        cube(&mut world, Affine3A::from_scale(Vec3::splat(0.05)));
        let far = cube(&mut world, Affine3A::from_translation(Vec3::NEG_Z * 3.0));
        assert_eq!(pick_ahead(&world), Some(far));
    }

    #[test]
    fn what_is_hidden_or_inactive_is_not_picked() {
        let mut world = world();
        let hidden = cube(&mut world, Affine3A::from_translation(Vec3::NEG_Z * 2.0));
        let child = cube(&mut world, Affine3A::from_translation(Vec3::NEG_Z * 3.0));
        let inactive = cube(&mut world, Affine3A::from_translation(Vec3::NEG_Z * 4.0));
        let last = cube(&mut world, Affine3A::from_translation(Vec3::NEG_Z * 5.0));
        world.insert(child, ChildOf(hidden)).unwrap();
        world.insert(hidden, Hidden).unwrap();
        world.insert(inactive, Inactive).unwrap();
        assert_eq!(pick_ahead(&world), Some(last));
        world.remove::<Hidden>(hidden);
        assert_eq!(pick_ahead(&world), Some(hidden));
    }

    /// The camera of the game does not show every layer.
    #[test]
    fn what_is_on_a_layer_that_the_view_leaves_out_is_not_picked() {
        let mut world = world();
        let near = cube(&mut world, Affine3A::from_translation(Vec3::NEG_Z * 2.0));
        let far = cube(&mut world, Affine3A::from_translation(Vec3::NEG_Z * 5.0));
        world.insert(near, Layer("map".to_owned())).unwrap();
        world.insert(far, Layer("game".to_owned())).unwrap();
        let picked = |layers: &[&str]| {
            let layers: Vec<_> = layers.iter().map(|&layer| layer.to_owned()).collect();
            let view = WorldView::new(&world);
            let seen = Seen {
                layers,
                ..Seen::default()
            };
            pick(view, &Extensions::default(), &seen, FORWARD)
        };
        assert_eq!(picked(&[]), Some(near));
        assert_eq!(picked(&["game"]), Some(far));
        assert_eq!(picked(&["game", "map"]), Some(near));
        assert_eq!(picked(&["sky"]), None);
    }

    /// The scale of the eye does not change the image.
    #[test]
    fn a_ray_goes_through_the_corner_of_the_image() {
        let eye = Viewpoint {
            place: Affine3A::from_scale_rotation_translation(
                Vec3::new(3.0, 1.0, 1.0),
                Quat::IDENTITY,
                Vec3::X,
            ),
            lens: Lens::Perspective {
                field_of_view: std::f32::consts::FRAC_PI_2,
            },
            near: 0.1,
        };
        let ray = Ray::through(&eye, Vec2::ZERO, 2.0);
        assert_eq!(ray.origin, Vec3::X);
        assert!(ray.direction.distance(Vec3::new(-2.0, 1.0, -1.0)) < 1e-5);
    }
}
