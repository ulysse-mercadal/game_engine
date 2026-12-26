//! Pushes the vertices of a mesh in or out, following a pattern.

mod noise;
mod relief;

pub use relief::Relief;

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use mesh_tools_types::{group_weights, thickness_directions};
use modeling_types::{Memory, Modifier, ModifierError, Places, provide_modifier};

/// More layers than this are too small to be seen.
const MOST_LAYERS: u32 = 8;
const SMALLEST_SIZE: f32 = 1e-4;

#[derive(Default)]
struct DisplacePlugin;

export_plugin!(DisplacePlugin);

impl LogicPlugin for DisplacePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("displace_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Displace>(registrar);
    }
}

/// Moves each vertex by a distance that a pattern gives.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.displace")]
pub struct Displace {
    /// What gives the distances.
    pub pattern: Pattern,
    /// The path of the image, from the folder of the project. Only for the pattern of an image.
    pub image: String,
    /// Where the vertices go.
    pub direction: Direction,
    /// How far the vertices go between the lowest and the highest values of the pattern.
    pub strength: f32,
    /// The value of the pattern, from 0 to 1, that moves nothing.
    pub middle: f32,
    /// How large the pattern is. It does not change an image, which follows the texture coordinates.
    pub size: f32,
    /// How many smaller layers are added to the clouds.
    pub detail: u32,
    /// Another one gives another pattern of the same kind.
    pub seed: u32,
    /// The group of vertices whose weights say how much each one moves. All of them move if it
    /// is empty or does not exist.
    pub group: String,
    /// The image that was read the last time, as it can be long.
    #[reflect(ignore)]
    pub relief: Memory<Relief>,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pattern {
    /// The same everywhere, with the value 1.
    Flat,
    #[default]
    Clouds,
    /// Bumps next to each other, each around a point.
    Cells,
    /// Rings around the vertical axis.
    Rings,
    /// The one of a file, laid by the texture coordinates: black is 0 and white is 1. The transparency
    /// is not looked at.
    Image,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    /// Away from the surface.
    #[default]
    Normal,
    X,
    Y,
    Z,
}

impl Default for Displace {
    fn default() -> Self {
        Self {
            pattern: Pattern::default(),
            image: String::new(),
            direction: Direction::default(),
            strength: 0.2,
            middle: 0.5,
            size: 0.5,
            detail: 2,
            seed: 0,
            group: String::new(),
            relief: Memory::default(),
        }
    }
}

impl Modifier for Displace {
    fn files(&self) -> Vec<String> {
        let is_used = self.pattern == Pattern::Image && !self.image.is_empty();
        is_used.then(|| self.image.clone()).into_iter().collect()
    }

    fn remember(&self, before: &Self) {
        self.relief.take_from(&before.relief);
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let values = self.values(mesh, places)?;
        let directions = self.directions(mesh);
        let weights = group_weights(mesh, &self.group);
        let mut moved = mesh.clone();
        let vertices = moved.positions_mut().iter_mut().zip(weights);
        for (((position, weight), direction), value) in vertices.zip(directions).zip(values) {
            let distance = (value - self.middle) * self.strength;
            *position += direction * distance * weight;
        }
        Ok(moved)
    }
}

impl Displace {
    /// Where each vertex goes.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one to change.
    fn directions(&self, mesh: &EditMesh) -> Vec<Vec3> {
        let everywhere = |axis| vec![axis; mesh.count(Domain::Vertex)];
        match self.direction {
            Direction::Normal => {
                let directions = thickness_directions(mesh, &Topology::new(mesh), |_| true);
                directions
                    .into_iter()
                    .map(Vec3::normalize_or_zero)
                    .collect()
            }
            Direction::X => everywhere(Vec3::X),
            Direction::Y => everywhere(Vec3::Y),
            Direction::Z => everywhere(Vec3::Z),
        }
    }

    /// The value of the pattern at each vertex, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one to change.
    /// * `places` - Has the file of the image.
    ///
    /// # Errors
    ///
    /// Fails if there is no image, or if it cannot be laid on the mesh.
    fn values(&self, mesh: &EditMesh, places: &Places) -> Result<Vec<f32>, ModifierError> {
        let positions = mesh.positions().iter();
        match (self.pattern, self.image.as_str()) {
            (Pattern::Image, "") => Err(ModifierError::new("choose an image")),
            (Pattern::Image, path) => {
                let file = places.file(path)?;
                let relief = self.relief.get_or(
                    |known| known.is_from(places, path),
                    || Relief::new(places.file_key(path), file),
                );
                relief.heights(mesh, self.middle)
            }
            _ => Ok(positions.map(|position| self.value(*position)).collect()),
        }
    }

    /// The pattern, from 0 to 1. It is not for an image, which has no place in the object.
    ///
    /// # Arguments
    ///
    /// * `position` - A place in the object.
    fn value(&self, position: Vec3) -> f32 {
        let place = position / self.size.max(SMALLEST_SIZE);
        match self.pattern {
            Pattern::Flat | Pattern::Image => 1.0,
            Pattern::Clouds => noise::clouds(place, self.detail.min(MOST_LAYERS), self.seed),
            Pattern::Cells => noise::cells(place, self.seed),
            Pattern::Rings => {
                let turns = place.with_y(0.0).length() * std::f32::consts::TAU;
                0.5 + 0.5 * turns.cos()
            }
        }
    }
}
