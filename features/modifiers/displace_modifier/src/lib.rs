//! Pushes the vertices of a mesh in or out, following a pattern.

mod noise;

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use mesh_tools_types::thickness_directions;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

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
    /// Where the vertices go.
    pub direction: Direction,
    /// How far the vertices go between the lowest and the highest values of the pattern.
    pub strength: f32,
    /// The value of the pattern, from 0 to 1, that moves nothing.
    pub middle: f32,
    /// How large the pattern is.
    pub size: f32,
    /// How many smaller layers are added to the clouds.
    pub detail: u32,
    /// Another one gives another pattern of the same kind.
    pub seed: u32,
    /// The group of vertices whose weights say how much each one moves. All of them move if it
    /// is empty or does not exist.
    pub group: String,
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
            direction: Direction::default(),
            strength: 0.2,
            middle: 0.5,
            size: 0.5,
            detail: 2,
            seed: 0,
            group: String::new(),
        }
    }
}

impl Modifier for Displace {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let directions = self.directions(mesh);
        let weights = mesh.weights();
        let group = weights.group(&self.group);
        let weight = |vertex| group.map_or(1.0, |group| weights.value(vertex, group));
        let mut moved = mesh.clone();
        let vertices = (0..).zip(moved.positions_mut());
        for ((vertex, position), direction) in vertices.zip(directions) {
            let distance = (self.value(*position) - self.middle) * self.strength;
            *position += direction * distance * weight(vertex);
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

    /// The pattern, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `position` - A place in the object.
    fn value(&self, position: Vec3) -> f32 {
        let place = position / self.size.max(SMALLEST_SIZE);
        match self.pattern {
            Pattern::Flat => 1.0,
            Pattern::Clouds => noise::clouds(place, self.detail.min(MOST_LAYERS), self.seed),
            Pattern::Cells => noise::cells(place, self.seed),
            Pattern::Rings => {
                let turns = place.with_y(0.0).length() * std::f32::consts::TAU;
                0.5 + 0.5 * turns.cos()
            }
        }
    }
}
