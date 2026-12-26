//! Deforms a mesh with the points of a cage around it.

mod cage;

pub use cage::{MakeCage, cage_size};

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use mesh_tools_types::group_weights;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier, provide_operation};

#[derive(Default)]
struct LatticePlugin;

export_plugin!(LatticePlugin);

impl LogicPlugin for LatticePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("lattice_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Lattice>(registrar);
        provide_operation::<MakeCage>(registrar);
    }
}

/// Deforms a mesh with the points of a cage around it: what is close to a point follows it.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.lattice")]
pub struct Lattice {
    /// The object with the cage, that the operation `mesh.make_cage` makes. Nothing changes without
    /// one.
    pub cage: Option<Entity>,
    /// How the mesh goes from a point to the next one.
    pub curve: Curve,
    /// How far vertices go, from 0 to 1.
    pub strength: f32,
    /// The group of vertices whose weights say how much each one moves. All of them move if it is
    /// empty or does not exist.
    pub group: String,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Curve {
    /// Each point pulls a large part of the mesh, that stays round.
    #[default]
    Soft,
    /// In a curve that goes through the points.
    Precise,
    /// Straight, with an angle at each point.
    Straight,
}

impl Default for Lattice {
    fn default() -> Self {
        Self {
            cage: None,
            curve: Curve::default(),
            strength: 1.0,
            group: String::new(),
        }
    }
}

impl Modifier for Lattice {
    fn objects(&self) -> Vec<Entity> {
        self.cage.into_iter().collect()
    }

    fn meshes(&self) -> Vec<Entity> {
        self.objects()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let Some(object) = self.cage else {
            return Ok(mesh.clone());
        };
        let (Some(cage), Some(place)) = (places.mesh(object), places.get(object)) else {
            return Err(ModifierError::new("the other object is not a cage"));
        };
        let size = cage_size(cage);
        let size = size.ok_or_else(|| ModifierError::new("the other object is not a cage"))?;
        let to_cage = place.inverse();
        if !to_cage.is_finite() {
            return Err(ModifierError::new("the cage is flat"));
        }
        let moves = (0..).zip(cage.positions());
        let moves = moves.map(|(point, now)| *now - cage::rest(size, point));
        let moves: Vec<_> = moves.collect();
        let weights = group_weights(mesh, &self.group);
        let mut deformed = mesh.clone();
        for (position, weight) in deformed.positions_mut().iter_mut().zip(weights) {
            let inside = to_cage.transform_point3(*position);
            let offset = self.curve.offset(size, &moves, inside);
            *position += place.transform_vector3(offset) * self.strength * weight;
        }
        Ok(deformed)
    }
}

impl Curve {
    /// How far a place goes, in the cage.
    ///
    /// # Arguments
    ///
    /// * `size` - How many points the cage has along each axis.
    /// * `moves` - How far each point went.
    /// * `inside` - The place, in the cage as it was made.
    fn offset(self, size: [u32; 3], moves: &[Vec3], inside: Vec3) -> Vec3 {
        let around = [0, 1, 2].map(|axis| self.around(size[axis], inside[axis] + 0.5));
        let mut offset = Vec3::ZERO;
        for (z, by_z) in around[2] {
            for (y, by_y) in around[1] {
                for (x, by_x) in around[0] {
                    let point = x + size[0] * (y + size[1] * z);
                    offset += moves[point as usize] * by_x * by_y * by_z;
                }
            }
        }
        offset
    }

    /// The points that pull a place along an axis, and how much each one does. The first and the last
    /// one go on past the cage.
    ///
    /// # Arguments
    ///
    /// * `count` - How many points there are along the axis.
    /// * `share` - Where the place is, from 0 to 1 between the first and the last one.
    fn around(self, count: u32, share: f32) -> [(u32, f32); 4] {
        let last = count - 1;
        let place = (share * last as f32).clamp(0.0, last as f32);
        let before = place.floor().min(last.saturating_sub(1) as f32);
        let part = place - before;
        let weights = self.weights(part);
        let point = |offset: i32| (before as i32 + offset).clamp(0, last as i32) as u32;
        [0, 1, 2, 3].map(|index| (point(index - 1), weights[index as usize]))
    }

    /// How much two points before a place and two after pull it.
    ///
    /// # Arguments
    ///
    /// * `part` - Where the place is, from 0 to 1 between the closest two.
    fn weights(self, part: f32) -> [f32; 4] {
        let rest = 1.0 - part;
        let (square, cube) = (part * part, part * part * part);
        match self {
            Self::Straight => [0.0, rest, part, 0.0],
            Self::Precise => [
                (-cube + 2.0 * square - part) / 2.0,
                (3.0 * cube - 5.0 * square + 2.0) / 2.0,
                (-3.0 * cube + 4.0 * square + part) / 2.0,
                (cube - square) / 2.0,
            ],
            Self::Soft => [
                rest * rest * rest / 6.0,
                (3.0 * cube - 6.0 * square + 4.0) / 6.0,
                (-3.0 * cube + 3.0 * square + 3.0 * part + 1.0) / 6.0,
                cube / 6.0,
            ],
        }
    }
}
