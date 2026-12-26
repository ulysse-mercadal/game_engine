//! Makes waves run on a mesh.

use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, Topology};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use mesh_tools_types::{group_weights, thickness_directions};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct WavePlugin;

export_plugin!(WavePlugin);

impl LogicPlugin for WavePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("wave_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Wave>(registrar);
    }
}

/// Makes waves run on the mesh, from its center. An animation of `moment` makes them move.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.wave")]
pub struct Wave {
    /// Where the waves go.
    pub shape: Shape,
    /// The top of a wave, in meters.
    pub height: f32,
    /// From a wave to the next one, in meters.
    pub length: f32,
    /// How narrow the top of a wave is: 0 for a round one.
    pub sharpness: f32,
    /// How far waves run in a second, in meters.
    pub speed: f32,
    /// The time that is shown, in seconds.
    pub moment: f32,
    /// When the first wave leaves the center.
    pub starts_at: f32,
    /// When no wave leaves the center anymore. They never stop without it.
    pub ends_at: Option<f32>,
    /// Moves the vertices away from the surface, and not up.
    pub follows_normals: bool,
    /// The group of vertices whose weights say how much each one moves. All of them move if it is
    /// empty or does not exist.
    pub group: String,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    /// All around the vertical axis, like those of a stone in the water.
    #[default]
    Rings,
    /// Both ways along the X axis.
    X,
    /// Both ways along the Z axis.
    Z,
}

/// Waves shorter than this cannot be seen.
const SHORTEST: f32 = 1e-4;

impl Default for Wave {
    fn default() -> Self {
        Self {
            shape: Shape::default(),
            height: 0.1,
            length: 0.5,
            sharpness: 1.5,
            speed: 1.0,
            moment: 2.0,
            starts_at: 0.0,
            ends_at: None,
            follows_normals: false,
            group: String::new(),
        }
    }
}

impl Modifier for Wave {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let directions = self.follows_normals.then(|| {
            let directions = thickness_directions(mesh, &Topology::new(mesh), |_| true);
            directions.into_iter().map(Vec3::normalize_or_zero)
        });
        let directions = directions
            .into_iter()
            .flatten()
            .chain(std::iter::repeat(Vec3::Y));
        let weights = group_weights(mesh, &self.group);
        let mut moved = mesh.clone();
        let vertices = moved.positions_mut().iter_mut().zip(weights);
        for ((position, weight), direction) in vertices.zip(directions) {
            *position += direction * self.at(self.distance(*position)) * weight;
        }
        Ok(moved)
    }
}

impl Wave {
    /// How far a wave runs to go to a place.
    ///
    /// # Arguments
    ///
    /// * `position` - A place in the object.
    fn distance(&self, position: Vec3) -> f32 {
        match self.shape {
            Shape::Rings => position.with_y(0.0).length(),
            Shape::X => position.x.abs(),
            Shape::Z => position.z.abs(),
        }
    }

    /// How high the waves are, from the ones that arrived there. Each of them starts and ends at
    /// zero, so the first and the last one do not cut the surface.
    ///
    /// # Arguments
    ///
    /// * `distance` - How far from the center.
    fn at(&self, distance: f32) -> f32 {
        let length = self.length.max(SHORTEST);
        let waves = |seconds: f32| seconds * self.speed / length;
        let place = waves(self.moment - self.starts_at) - distance / length;
        let last = self.ends_at.map(|end| waves(end - self.starts_at));
        if place < 0.0 || last.is_some_and(|last| place.floor() >= last) {
            return 0.0;
        }
        let from_top = place.fract() * 2.0 - 1.0;
        self.height * self.profile(from_top)
    }

    /// The shape of a wave, from 0 at both ends to 1 at the top.
    ///
    /// # Arguments
    ///
    /// * `from_top` - From -1 to 1, with the top at 0.
    fn profile(&self, from_top: f32) -> f32 {
        const LEAST: f32 = 0.05;
        let sharpness = self.sharpness.max(LEAST).powi(2);
        let bell = |from_top: f32| (-from_top * from_top * sharpness).exp();
        (bell(from_top) - bell(1.0)) / (1.0 - bell(1.0))
    }
}
