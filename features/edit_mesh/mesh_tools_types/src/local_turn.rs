use glam::{Mat3, Quat, Vec3};

/// The turn that brings directions as close as possible to others, all together.
///
/// It turns little by little towards the directions, as Müller and others do in "A robust method to
/// extract the rotational part of deformations". So it has an answer even for directions that are all
/// on the same line.
///
/// # Arguments
///
/// * `pairs` - Each direction before and after, and how much it counts.
pub fn local_turn(pairs: impl IntoIterator<Item = (Vec3, Vec3, f32)>) -> Quat {
    const MOST_STEPS: u32 = 30;
    const ENOUGH: f32 = 1e-6;
    let mut moves = Mat3::ZERO;
    for (before, after, weight) in pairs {
        let outer = |by: f32| after * by * weight;
        moves += Mat3::from_cols(outer(before.x), outer(before.y), outer(before.z));
    }
    let mut turn = start(&moves);
    for _ in 0..MOST_STEPS {
        let turned = Mat3::from_quat(turn);
        let columns = [0, 1, 2].map(|column| (turned.col(column), moves.col(column)));
        let across: Vec3 = columns.iter().map(|(old, new)| old.cross(*new)).sum();
        let along: f32 = columns.iter().map(|(old, new)| old.dot(*new)).sum();
        let sine = across.length();
        let angle = sine.atan2(along);
        if angle < ENOUGH || sine <= f32::MIN_POSITIVE {
            break;
        }
        turn = (Quat::from_axis_angle(across / sine, angle) * turn).normalize();
    }
    turn
}

/// Where to start from: no turn, or a half turn that is closer to the answer. From no turn, the opposite
/// of the directions would seem as good as them.
///
/// # Arguments
///
/// * `moves` - What the directions became.
fn start(moves: &Mat3) -> Quat {
    let closeness = |turn: Quat| -> f32 {
        let axes = [0, 1, 2].map(|column| (turn * Vec3::AXES[column]).dot(moves.col(column)));
        axes.iter().sum()
    };
    let half_turns = Vec3::AXES.map(|axis| Quat::from_vec4(axis.extend(0.0)));
    half_turns.into_iter().fold(Quat::IDENTITY, |best, turn| {
        match closeness(turn) > closeness(best) {
            true => turn,
            false => best,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_is_found_from_what_it_did() {
        let turn = Quat::from_rotation_y(2.0) * Quat::from_rotation_x(0.5);
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        let found = local_turn(axes.map(|axis| (axis, turn * axis * 3.0, 1.0)));
        assert!(found.angle_between(turn) < 1e-2, "{found} {turn}");
        let flat = local_turn([(Vec3::X, Vec3::Z, 1.0)]);
        assert!((flat * Vec3::X).distance(Vec3::Z) < 1e-2);
        assert_eq!(local_turn([]), Quat::IDENTITY);
        for axis in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(0.6, 0.8, 0.0)] {
            let half = Quat::from_vec4(axis.extend(0.0));
            let weights = [(Vec3::X, 1.0), (Vec3::Y, 3.0), (Vec3::Z, 0.5)];
            let found = local_turn(weights.map(|(way, weight)| (way, half * way, weight)));
            for way in Vec3::AXES {
                assert!((found * way).distance(half * way) < 1e-2, "{axis} {found}");
            }
        }
    }
}
