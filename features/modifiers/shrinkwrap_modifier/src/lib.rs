//! Brings a mesh to the surface of another one.

use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, Topology};
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use mesh_tools_types::{MeshRays, SurfacePoint, group_weights, in_parallel, thickness_directions};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct ShrinkwrapPlugin;

export_plugin!(ShrinkwrapPlugin);

impl LogicPlugin for ShrinkwrapPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("shrinkwrap_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Shrinkwrap>(registrar);
    }
}

/// Brings the vertices to the surface of another object.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.shrinkwrap")]
pub struct Shrinkwrap {
    /// The object with the surface. Nothing changes without one.
    pub object: Option<Entity>,
    /// How each vertex finds its place on the surface.
    pub method: Method,
    /// Which vertices move.
    pub side: Side,
    /// How far from the surface they stop, in meters.
    pub distance: f32,
    /// Vertices with a longer way to go stay where they are.
    pub farthest: Option<f32>,
    /// The group of vertices whose weights say how much each one moves. All of them move if it is
    /// empty or does not exist.
    pub group: String,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    /// The closest place.
    #[default]
    Nearest,
    /// Straight out of the mesh or into it, whichever is closer.
    Normals,
    /// Along the X axis of the object, both ways.
    X,
    /// Along the Y axis.
    Y,
    /// Along the Z axis.
    Z,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    /// All of them, to stay on the side where they are.
    #[default]
    Same,
    /// All of them, to be outside.
    Above,
    /// Those that are inside or too close, to be outside.
    Outside,
    /// Those that are outside or too close, to be inside.
    Inside,
}

/// The surface to go to, from the object that has the modifier.
struct Target {
    rays: MeshRays,
    /// The outside at each vertex.
    normals: Vec<Vec3>,
    farthest: f32,
}

impl Default for Shrinkwrap {
    fn default() -> Self {
        Self {
            object: None,
            method: Method::default(),
            side: Side::default(),
            distance: 0.0,
            farthest: None,
            group: String::new(),
        }
    }
}

impl Modifier for Shrinkwrap {
    fn objects(&self) -> Vec<Entity> {
        self.object.into_iter().collect()
    }

    fn meshes(&self) -> Vec<Entity> {
        self.objects()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let Some(object) = self.object else {
            return Ok(mesh.clone());
        };
        let (surface, place) = places.followed(object)?;
        let surface = EditMesh::default().joined(surface, place);
        let target = Target::new(&surface, self.farthest.unwrap_or(f32::MAX.sqrt()));
        let normals = (self.method == Method::Normals)
            .then(|| thickness_directions(mesh, &Topology::new(mesh), |_| true));
        let weights = group_weights(mesh, &self.group);
        let mut moved = mesh.clone();
        let end = |vertex: usize| {
            let position = mesh.position(vertex as u32);
            let point = match (self.method, &normals) {
                (Method::X, _) => target.across(position, Vec3::X),
                (Method::Y, _) => target.across(position, Vec3::Y),
                (Method::Z, _) => target.across(position, Vec3::Z),
                (_, Some(normals)) => target.across(position, normals[vertex]),
                _ => target.rays.nearest(position, target.farthest),
            };
            point.map_or(position, |point| {
                self.end(position, &point, target.outside(position, &point))
            })
        };
        let ends = in_parallel(weights.len(), end);
        let vertices = moved.positions_mut().iter_mut().zip(ends);
        for ((position, end), weight) in vertices.zip(weights) {
            *position = position.lerp(end, weight);
        }
        Ok(moved)
    }
}

impl Shrinkwrap {
    /// Where a vertex goes.
    ///
    /// # Arguments
    ///
    /// * `position` - Where it is.
    /// * `point` - Its place on the surface.
    /// * `outside` - The direction of the outside there.
    fn end(&self, position: Vec3, point: &SurfacePoint, outside: Vec3) -> Vec3 {
        let height = (position - point.place).dot(outside);
        match self.side {
            Side::Outside if height >= self.distance => position,
            Side::Inside if height <= -self.distance => position,
            Side::Same if height < 0.0 => point.place - outside * self.distance,
            Side::Inside => point.place - outside * self.distance,
            Side::Same | Side::Above | Side::Outside => point.place + outside * self.distance,
        }
    }
}

impl Target {
    /// Prepares a surface.
    ///
    /// # Arguments
    ///
    /// * `surface` - The mesh that has it.
    /// * `farthest` - How far to look for it.
    fn new(surface: &EditMesh, farthest: f32) -> Self {
        Self {
            rays: MeshRays::whole(surface),
            normals: thickness_directions(surface, &Topology::new(surface), |_| true),
            farthest,
        }
    }

    /// The closest place of the surface in a direction or in the other one.
    ///
    /// # Arguments
    ///
    /// * `from` - Where to start.
    /// * `direction` - Where to look.
    fn across(&self, from: Vec3, direction: Vec3) -> Option<SurfacePoint> {
        let direction = direction.try_normalize()?;
        let mut longest = self.farthest;
        let mut place = None;
        for way in [direction, -direction] {
            if let Some(hit) = self.rays.hit(from, way, 0.0..longest) {
                longest = hit.distance;
                place = Some(from + way * hit.distance);
            }
        }
        self.rays.nearest(place?, f32::MAX.sqrt())
    }

    /// The direction from a place of the surface to its outside, seen from a point. On a sharp edge,
    /// it goes to the point, as no face there has a better one.
    ///
    /// # Arguments
    ///
    /// * `from` - The point.
    /// * `point` - The place.
    fn outside(&self, from: Vec3, point: &SurfacePoint) -> Vec3 {
        const SMALLEST: f32 = 1e-5;
        let normal = point.mix(&self.normals).normalize_or_zero();
        let way = from - point.place;
        if way.length() <= SMALLEST * (1.0 + from.length()) {
            return normal;
        }
        way.normalize() * if way.dot(normal) < 0.0 { -1.0 } else { 1.0 }
    }
}
