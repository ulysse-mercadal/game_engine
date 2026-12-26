use glam::{DQuat, DVec3, DVec4, Quat, Vec3};
use std::array::from_fn;

/// A symmetric table of four rows.
type Table = [[f64; 4]; 4];

/// The turn that brings directions as close as possible to others, all together.
///
/// It is the method of Horn in "Closed-form solution of absolute orientation using unit quaternions". If
/// several turns are as good, as for directions that are all on the same line, it is the shortest one.
///
/// # Arguments
///
/// * `pairs` - Each direction before and after, and how much it counts.
pub fn local_turn(pairs: impl IntoIterator<Item = (Vec3, Vec3, f32)>) -> Quat {
    /// Turns that are this close to the best one, compared to it, are as good.
    const AS_GOOD: f64 = 1e-6;
    let mut moves = [DVec3::ZERO; 3];
    for (before, after, weight) in pairs {
        let after = after.as_dvec3() * f64::from(weight);
        for (axis, moved) in moves.iter_mut().enumerate() {
            *moved += after * f64::from(before[axis]);
        }
    }
    let (values, turns) = own_directions(closeness(moves));
    let best = (0..4).max_by(|one, other| values[*one].total_cmp(&values[*other]));
    let best = best.unwrap_or_default();
    let largest = values.iter().fold(0.0_f64, |most, it| most.max(it.abs()));
    let as_good = (0..4).filter(|turn| values[best] - values[*turn] <= largest * AS_GOOD);
    let shortest: DVec4 = as_good.map(|turn| turns[turn] * turns[turn].x).sum();
    let turn = match shortest.length() > AS_GOOD {
        true => shortest,
        false => turns[best],
    };
    let turn = turn.normalize();
    DQuat::from_xyzw(turn.y, turn.z, turn.w, turn.x).as_quat()
}

/// How close to the directions each turn brings them: it is the product of the turn, of this table and of the
/// turn again. The first number of a turn is the one without an axis.
///
/// # Arguments
///
/// * `moves` - What each axis becomes.
fn closeness(moves: [DVec3; 3]) -> Table {
    let [x, y, z] = moves;
    [
        [x.x + y.y + z.z, y.z - z.y, z.x - x.z, x.y - y.x],
        [y.z - z.y, x.x - y.y - z.z, x.y + y.x, z.x + x.z],
        [z.x - x.z, x.y + y.x, y.y - x.x - z.z, y.z + z.y],
        [x.y - y.x, z.x + x.z, y.z + z.y, z.z - x.x - y.y],
    ]
}

/// The directions that a table does not turn, and how much it makes each one longer. This is the method of
/// Jacobi: it turns the table until only its diagonal is left.
///
/// # Arguments
///
/// * `table` - The table.
fn own_directions(mut table: Table) -> ([f64; 4], [DVec4; 4]) {
    const PAIRS: [[usize; 2]; 6] = [[0, 1], [2, 3], [0, 2], [1, 3], [0, 3], [1, 2]];
    const ROUNDS: usize = 8;
    let mut directions = DVec4::AXES;
    for [a, b] in (0..ROUNDS).flat_map(|_| PAIRS) {
        let across = table[a][b];
        if across == 0.0 {
            continue;
        }
        let slope = (table[b][b] - table[a][a]) / (2.0 * across);
        let tangent = 1.0_f64.copysign(slope) / (slope.abs() + slope.hypot(1.0));
        let cosine = tangent.hypot(1.0).recip();
        let sine = tangent * cosine;
        for row in &mut table {
            let [one, other] = [row[a], row[b]];
            row[a] = cosine * one - sine * other;
            row[b] = sine * one + cosine * other;
        }
        let [one, other] = [table[a], table[b]];
        table[a] = from_fn(|column| cosine * one[column] - sine * other[column]);
        table[b] = from_fn(|column| sine * one[column] + cosine * other[column]);
        let [one, other] = [directions[a], directions[b]];
        directions[a] = one * cosine - other * sine;
        directions[b] = one * sine + other * cosine;
    }
    ([0, 1, 2, 3].map(|row| table[row][row]), directions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_is_found_from_what_it_did() {
        let turn = Quat::from_rotation_y(2.0) * Quat::from_rotation_x(0.5);
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        let found = local_turn(axes.map(|axis| (axis, turn * axis * 3.0, 1.0)));
        assert!(found.angle_between(turn) < 1e-4, "{found} {turn}");
        let flat = local_turn([(Vec3::X, Vec3::Z, 1.0)]);
        assert!((flat * Vec3::X).distance(Vec3::Z) < 1e-5);
        assert!((flat * Vec3::Y).distance(Vec3::Y) < 1e-5);
        assert_eq!(local_turn([]), Quat::IDENTITY);
        for axis in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(0.6, 0.8, 0.0)] {
            let half = Quat::from_vec4(axis.extend(0.0));
            let weights = [(Vec3::X, 1.0), (Vec3::Y, 3.0), (Vec3::Z, 0.5)];
            let found = local_turn(weights.map(|(way, weight)| (way, half * way, weight)));
            for way in Vec3::AXES {
                assert!((found * way).distance(half * way) < 1e-4, "{axis} {found}");
            }
        }
    }

    #[test]
    fn any_turn_is_found_from_any_directions() {
        let number = |index: u32, seed: u32| ((index + 1) as f32 * seed as f32 * 0.7312).sin();
        let way = |index| Vec3::from_array([1, 2, 3].map(|seed| number(index, seed)));
        for index in 0..5000 {
            let turn = Quat::from_axis_angle(way(index).normalize(), number(index, 4) * 3.1);
            let ways = [5000, 10_000, 15_000].map(|start| way(start + index).normalize());
            let found = local_turn(ways.map(|way| (way, turn * way, 1.0)));
            for way in ways {
                let gap = (found * way).distance(turn * way);
                assert!(gap < 2e-3, "{index} {gap}");
            }
        }
    }
}
