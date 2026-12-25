use edit_mesh_types::{Domain, EditMesh, Weight, Weights};

/// Ends and starts of names that tell a side, with the ones of the other side.
const SIDES: [[&str; 2]; 6] = [
    ["L", "R"],
    ["l", "r"],
    ["Left", "Right"],
    ["left", "right"],
    ["Gauche", "Droite"],
    ["gauche", "droite"],
];
/// What separates a letter from the rest of the name.
const SEPARATORS: [char; 4] = ['.', '_', '-', ' '];

/// Makes the reflected half of a mesh follow the bones of the other side: the left hand becomes
/// a right one.
///
/// # Arguments
///
/// * `mesh` - both halves
/// * `side` - for each vertex, how much of it is reflected: 0 for one of the first half, 1 for
///   its reflection, and a half for one that is in the middle
pub fn swap_groups(mesh: &mut EditMesh, side: impl Fn(u32) -> f32) {
    let old = mesh.weights();
    let mut groups = old.groups().to_vec();
    let mut others = Vec::with_capacity(groups.len());
    for (index, name) in old.groups().iter().enumerate() {
        let other = opposite(name).map(|name| position(&mut groups, name));
        others.push(other.unwrap_or(index as u32));
    }
    if others.iter().zip(0..).all(|(other, group)| *other == group) {
        return;
    }
    let vertices = (0..mesh.count(Domain::Vertex) as u32).map(|vertex| {
        let part = side(vertex);
        let mut mixed: Vec<Weight> = Vec::new();
        for weight in old.of(vertex) {
            add(&mut mixed, weight.group, weight.value * (1.0 - part));
            add(
                &mut mixed,
                others[weight.group as usize],
                weight.value * part,
            );
        }
        mixed
    });
    let weights = Weights::new(groups, vertices.collect());
    if let Ok(weights) = weights {
        mesh.set_weights(weights)
            .expect("there is one list for each vertex");
    }
}

/// Where a group is. It is added if it is not there.
///
/// # Arguments
///
/// * `groups` - the names of all of them
/// * `name` - the one to find
fn position(groups: &mut Vec<String>, name: String) -> u32 {
    let known = groups.iter().position(|group| *group == name);
    let position = known.unwrap_or_else(|| {
        groups.push(name);
        groups.len() - 1
    });
    position as u32
}

/// Adds to the weight of a group.
///
/// # Arguments
///
/// * `weights` - those of a vertex
/// * `group` - the one to change
/// * `value` - what to add
fn add(weights: &mut Vec<Weight>, group: u32, value: f32) {
    match weights.iter_mut().find(|weight| weight.group == group) {
        Some(weight) => weight.value += value,
        None if value > 0.0 => weights.push(Weight { group, value }),
        None => {}
    }
}

/// The same name for the other side, such as "Hand.R" for "Hand.L". `None` if the name does not
/// tell a side.
///
/// # Arguments
///
/// * `name` - the one of a bone
fn opposite(name: &str) -> Option<String> {
    let pairs = SIDES.into_iter().flat_map(|[a, b]| [[a, b], [b, a]]);
    let mut others = pairs.filter_map(|[side, other]| {
        let is_letter = side.len() == 1;
        let is_apart = |rest: &str, next: Option<char>| {
            !rest.is_empty() && (!is_letter || next.is_some_and(|it| SEPARATORS.contains(&it)))
        };
        let start = name.strip_suffix(side);
        let start = start.filter(|rest| is_apart(rest, rest.chars().next_back()));
        let end = name.strip_prefix(side);
        let end = end.filter(|rest| is_apart(rest, rest.chars().next()));
        let ends = start.map(|rest| format!("{rest}{other}"));
        ends.or_else(|| end.map(|rest| format!("{other}{rest}")))
    });
    others.next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_have_an_opposite() {
        let pairs = [
            ("Hand.L", "Hand.R"),
            ("arm_r", "arm_l"),
            ("L_leg", "R_leg"),
            ("LeftFoot", "RightFoot"),
            ("Bras gauche", "Bras droite"),
        ];
        for (name, other) in pairs {
            assert_eq!(opposite(name).as_deref(), Some(other));
            assert_eq!(opposite(other).as_deref(), Some(name));
        }
        for name in ["Tail", "L", "spine", "Controller", ""] {
            assert_eq!(opposite(name), None, "{name}");
        }
    }
}
