use edit_mesh_types::{Domain, EditMesh, Weight, Weights, opposite_side};

/// Makes the reflected half of a mesh follow the bones of the other side: the left hand becomes
/// a right one.
///
/// # Arguments
///
/// * `mesh` - Both halves.
/// * `side` - For each vertex, how much of it is reflected: 0 for one of the first half, 1 for
///   its reflection, and a half for one that is in the middle.
pub fn swap_groups(mesh: &mut EditMesh, side: impl Fn(u32) -> f32) {
    let old = mesh.weights();
    let mut groups = old.groups().to_vec();
    let mut others = Vec::with_capacity(groups.len());
    for (index, name) in old.groups().iter().enumerate() {
        let other = opposite_side(name).map(|name| position(&mut groups, name));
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
/// * `groups` - The names of all of them.
/// * `name` - The one to find.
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
/// * `weights` - Those of a vertex.
/// * `group` - The one to change.
/// * `value` - What to add.
fn add(weights: &mut Vec<Weight>, group: u32, value: f32) {
    match weights.iter_mut().find(|weight| weight.group == group) {
        Some(weight) => weight.value += value,
        None if value > 0.0 => weights.push(Weight { group, value }),
        None => {}
    }
}
