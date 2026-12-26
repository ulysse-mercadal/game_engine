//! Mixes the moves of several bones.

use glam::{Affine3A, Mat3A, Quat, Vec3, Vec4};
use mesh_tools_types::local_turn;

/// The moves of the bones, ready to be mixed.
pub enum Blend<'a> {
    /// The average of where each bone would put a vertex: a large twist makes it thinner.
    Average(&'a [Affine3A]),
    /// The average of the turns, as Kavan and others do in "Geometric skinning with approximate dual
    /// quaternion blending".
    Turns(Vec<Turned>),
}

/// The move of a bone: it changes the size, then turns, then goes elsewhere.
pub struct Turned {
    size: Mat3A,
    turn: Vec4,
    /// Half of the way, mixed with the turn.
    way: Vec4,
}

impl<'a> Blend<'a> {
    /// Prepares the moves.
    ///
    /// # Arguments
    ///
    /// * `moves` - The one of each bone.
    /// * `keeps_volume` - Whether what twists keeps its thickness.
    pub fn new(moves: &'a [Affine3A], keeps_volume: bool) -> Self {
        match keeps_volume {
            true => Self::Turns(moves.iter().map(Turned::new).collect()),
            false => Self::Average(moves),
        }
    }

    /// Where a vertex goes. It stays if no bone pulls it.
    ///
    /// # Arguments
    ///
    /// * `position` - Where it is.
    /// * `pulls` - Bones, and how much each one pulls it.
    pub fn moved(&self, position: Vec3, pulls: &[(usize, f32)]) -> Vec3 {
        let total: f32 = pulls.iter().map(|(_, pull)| pull).sum();
        if total <= 0.0 {
            return position;
        }
        let pulls = pulls.iter().map(|(bone, pull)| (*bone, pull / total));
        match self {
            Self::Average(moves) => pulls
                .map(|(bone, pull)| moves[bone].transform_point3(position) * pull)
                .sum(),
            Self::Turns(moves) => Turned::mix(moves, pulls).moved(position),
        }
    }
}

impl Turned {
    /// Divides a move in its parts. One that is slanted or flat has no turn of its own: the closest one
    /// is taken, and the rest is in the size.
    ///
    /// # Arguments
    ///
    /// * `place` - The move.
    fn new(place: &Affine3A) -> Self {
        let moves = place.matrix3;
        let columns = [moves.x_axis, moves.y_axis, moves.z_axis].map(Vec3::from);
        let pairs = Vec3::AXES.into_iter().zip(columns);
        let turn = local_turn(pairs.map(|(axis, moved)| (axis, moved, 1.0)));
        let way = Vec3::from(place.translation);
        let half = Quat::from_vec4((way / 2.0).extend(0.0)) * turn;
        Self {
            size: Mat3A::from_quat(turn.inverse()) * moves,
            turn: turn.into(),
            way: half.into(),
        }
    }

    /// The average of moves. A turn and its opposite are the same: those that are far from the first
    /// one are replaced by their opposite.
    ///
    /// # Arguments
    ///
    /// * `moves` - The one of each bone.
    /// * `pulls` - Bones, and how much each one counts.
    fn mix(moves: &[Self], pulls: impl Iterator<Item = (usize, f32)>) -> Self {
        let mut mixed = Self {
            size: Mat3A::ZERO,
            turn: Vec4::ZERO,
            way: Vec4::ZERO,
        };
        let mut first = None;
        for (bone, pull) in pulls {
            let Self { size, turn, way } = &moves[bone];
            let is_far = turn.dot(*first.get_or_insert(*turn)) < 0.0;
            let signed = if is_far { -pull } else { pull };
            mixed.size += *size * pull;
            mixed.turn += *turn * signed;
            mixed.way += *way * signed;
        }
        mixed
    }

    /// Where a vertex goes.
    ///
    /// # Arguments
    ///
    /// * `position` - Where it is.
    fn moved(&self, position: Vec3) -> Vec3 {
        let length = self.turn.length();
        let turn = Quat::from_vec4(self.turn / length);
        let way = Quat::from_vec4(self.way / length) * turn.conjugate();
        turn * Vec3::from(self.size * glam::Vec3A::from(position)) + way.xyz() * 2.0
    }
}
