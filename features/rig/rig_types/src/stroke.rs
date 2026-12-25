use edit_mesh_types::{
    Domain, EditMesh, EditMeshError, NearPoints, Weight, Weights, opposite_side,
};
use glam::Vec3;
use std::collections::{BTreeMap, HashSet};

/// How close the two sides of a mesh must be to go together, as a part of its size.
const SAME_PLACE: f32 = 1e-4;

/// What a brush does to the weight of a vertex. Returns the weight for the full strength.
pub type WeightEffect = fn(&WeightSample) -> f32;

/// A vertex below a brush, for one bone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeightSample {
    /// Its weight now.
    pub weight: f32,
    /// The weight that the user chose.
    pub chosen: f32,
    /// The average of the vertices around it.
    pub around: f32,
    /// The average of what is below the brush.
    pub below: f32,
}

/// What the user holds during a stroke. It may change from one mark to another.
#[derive(Clone, Copy, Debug)]
pub struct WeightBrush {
    pub effect: WeightEffect,
    /// From 0 to 1.
    pub weight: f32,
    /// Whether passing twice at the same place changes more. Otherwise the whole stroke is like
    /// a single mark.
    pub builds_up: bool,
}

/// What a stroke is about.
#[derive(Clone, Debug, PartialEq)]
pub struct StrokeTarget<'a> {
    /// The bone that gets the weights.
    pub bone: &'a str,
    /// All those that pull the mesh. The other groups of vertices never change.
    pub bones: &'a HashSet<String>,
    /// Paints the other side of the mesh along X too, for the bone of the other side. A bone in the
    /// middle gets both sides, and nothing more happens if the mesh does not follow the other bone.
    pub is_symmetric: bool,
    /// Makes the weights of the bones of each vertex add up to 1, by changing those of the other
    /// bones. A vertex that follows no other one keeps what the brush gave.
    pub keeps_sum: bool,
}

/// A vertex that the brush touches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub vertex: u32,
    /// How much, from 0 to 1.
    pub amount: f32,
}

/// A change of the weights of a mesh that goes on for as long as the user holds the mouse.
pub struct WeightStroke {
    mesh: EditMesh,
    /// The bone, then the one of the other side if it is not the same.
    painted: Vec<Painted>,
    /// The vertices on the other side for each vertex. Empty without symmetry.
    twins: Vec<Vec<u32>>,
    around: Vec<Vec<u32>>,
    /// Whether each group is one of the bones.
    is_bone: Vec<bool>,
    keeps_sum: bool,
    /// Whether something changed since the last result.
    has_changed: bool,
}

/// The weights of a bone during a stroke, for each vertex.
struct Painted {
    group: u32,
    before: Vec<f32>,
    weights: Vec<f32>,
    /// The strongest that the brush was. Zero for the vertices that it did not touch.
    strongest: Vec<f32>,
}

impl WeightStroke {
    /// Starts a stroke. Nothing changes until the first mark.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What is painted, with its weights.
    /// * `target` - What to change.
    pub fn new(mesh: &EditMesh, target: &StrokeTarget) -> Self {
        let old = mesh.weights();
        let mut groups = old.groups().to_vec();
        let other = opposite_side(target.bone).filter(|_| target.is_symmetric);
        let is_followed = |name: &String| target.bones.contains(name);
        let is_symmetric = target.is_symmetric && other.as_ref().is_none_or(is_followed);
        let other = other.filter(is_followed);
        let painted = std::iter::once(target.bone.to_owned()).chain(other);
        let painted = painted.map(|name| Painted::new(mesh, group_of(&mut groups, name)));
        let painted = painted.collect();
        Self {
            painted,
            twins: match is_symmetric {
                true => twins(mesh.positions()),
                false => Vec::new(),
            },
            around: neighbours(mesh),
            is_bone: groups
                .iter()
                .map(|name| target.bones.contains(name))
                .collect(),
            keeps_sum: target.keeps_sum,
            has_changed: false,
            mesh: with_groups(mesh, groups),
        }
    }

    /// Leaves a mark.
    ///
    /// # Arguments
    ///
    /// * `touched` - The vertices below the brush, each one once.
    /// * `brush` - What the user holds.
    pub fn mark(&mut self, touched: &[Touch], brush: &WeightBrush) {
        let twins = touched.iter().flat_map(|touch| {
            let twins = self.twins.get(touch.vertex as usize);
            let twins = twins.into_iter().flatten();
            twins.map(|vertex| Touch {
                vertex: *vertex,
                ..*touch
            })
        });
        let twins = strongest(twins);
        self.has_changed |= match self.painted.as_mut_slice() {
            [one, other] => {
                one.mark(touched, brush, &self.around) | other.mark(&twins, brush, &self.around)
            }
            [one] => one.mark(
                &strongest(touched.iter().chain(&twins).copied()),
                brush,
                &self.around,
            ),
            _ => false,
        };
    }

    /// The mesh with its new weights, or `None` if nothing changed since the last time.
    pub fn take_result(&mut self) -> Option<Result<EditMesh, EditMeshError>> {
        std::mem::take(&mut self.has_changed).then(|| self.result())
    }

    /// The mesh with its new weights.
    ///
    /// # Errors
    ///
    /// Never for a mesh that is not broken.
    fn result(&self) -> Result<EditMesh, EditMeshError> {
        let old = self.mesh.weights();
        let count = self.mesh.count(Domain::Vertex) as u32;
        let vertices = (0..count).map(|vertex| self.weights_of(old, vertex));
        let weights = Weights::new(old.groups().to_vec(), vertices.collect())?;
        let mut mesh = self.mesh.clone();
        mesh.set_weights(weights)?;
        Ok(mesh)
    }

    /// The new weights of a vertex.
    ///
    /// # Arguments
    ///
    /// * `old` - Those of the mesh before the stroke.
    /// * `vertex` - Which one.
    fn weights_of(&self, old: &Weights, vertex: u32) -> Vec<Weight> {
        let index = vertex as usize;
        let touched = |it: &&Painted| it.strongest[index] > 0.0;
        let painted = self.painted.iter().filter(touched);
        let painted = painted.map(|it| Weight {
            group: it.group,
            value: it.weights[index],
        });
        let mut painted: Vec<_> = painted.collect();
        let mut weights = old.of(vertex).to_vec();
        if painted.is_empty() {
            return weights;
        }
        weights.retain(|old| painted.iter().all(|new| new.group != old.group));
        if self.keeps_sum {
            self.keep_sum(&mut painted, &mut weights);
        }
        weights.extend(painted);
        weights.retain(|weight| weight.value > 0.0);
        weights
    }

    /// Makes the weights of the bones add up to 1. Alone, the painted ones stay as they are.
    ///
    /// # Arguments
    ///
    /// * `painted` - Those that the user chose, which change as little as possible.
    /// * `others` - All the others of the vertex, those of groups that are not bones included.
    fn keep_sum(&self, painted: &mut [Weight], others: &mut [Weight]) {
        let sum: f32 = painted.iter().map(|weight| weight.value).sum();
        if sum > 1.0 {
            painted.iter_mut().for_each(|weight| weight.value /= sum);
        }
        let is_bone = |weight: &&mut Weight| self.is_bone[weight.group as usize];
        let mut others: Vec<_> = others.iter_mut().filter(is_bone).collect();
        let rest: f32 = others.iter().map(|weight| weight.value).sum();
        if rest > 0.0 {
            let factor = (1.0 - sum).max(0.0) / rest;
            others.iter_mut().for_each(|weight| weight.value *= factor);
        }
    }
}

impl Painted {
    /// The weights of a group before the stroke.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What has the weights.
    /// * `group` - Its position, that may be past the last group of the mesh.
    fn new(mesh: &EditMesh, group: u32) -> Self {
        let vertices = 0..mesh.count(Domain::Vertex) as u32;
        let before = vertices.map(|vertex| mesh.weights().value(vertex, group));
        let before: Vec<_> = before.collect();
        Self {
            group,
            weights: before.clone(),
            strongest: vec![0.0; before.len()],
            before,
        }
    }

    /// Changes the weights below the brush, all of them from those before the mark. Returns
    /// whether one did.
    ///
    /// # Arguments
    ///
    /// * `touched` - The vertices, each one once.
    /// * `brush` - What the user holds.
    /// * `around` - The neighbours of each vertex of the mesh.
    fn mark(&mut self, touched: &[Touch], brush: &WeightBrush, around: &[Vec<u32>]) -> bool {
        let from = match brush.builds_up {
            true => &self.weights,
            false => &self.before,
        };
        let below = average(from, touched.iter().map(|it| (it.vertex, it.amount)));
        let is_new = |touch: &&Touch| {
            let strongest = self.strongest[touch.vertex as usize];
            touch.amount > 0.0 && (brush.builds_up || touch.amount > strongest)
        };
        let changes = touched.iter().filter(is_new).map(|touch| {
            let index = touch.vertex as usize;
            let weight = from[index];
            let beside = around[index].iter().map(|vertex| (*vertex, 1.0));
            let new = (brush.effect)(&WeightSample {
                weight,
                chosen: brush.weight,
                around: average(from, beside).unwrap_or(weight),
                below: below.unwrap_or(weight),
            });
            (*touch, weight + (new - weight) * touch.amount)
        });
        let changes: Vec<_> = changes.collect();
        for (touch, weight) in &changes {
            let index = touch.vertex as usize;
            self.weights[index] = weight.clamp(0.0, 1.0);
            self.strongest[index] = self.strongest[index].max(touch.amount);
        }
        !changes.is_empty()
    }
}

/// The average of some weights, or `None` if there is nothing.
///
/// # Arguments
///
/// * `weights` - One for each vertex of the mesh.
/// * `vertices` - Which ones, and how much each one counts.
fn average(weights: &[f32], vertices: impl Iterator<Item = (u32, f32)>) -> Option<f32> {
    let sums = vertices.fold((0.0, 0.0), |(sum, total), (vertex, amount)| {
        (sum + weights[vertex as usize] * amount, total + amount)
    });
    let (sum, total) = sums;
    (total > 0.0).then(|| sum / total)
}

/// Each vertex once, with its strongest amount.
///
/// # Arguments
///
/// * `touched` - Vertices, that can be there several times.
fn strongest(touched: impl Iterator<Item = Touch>) -> Vec<Touch> {
    let mut all: BTreeMap<u32, f32> = BTreeMap::new();
    for touch in touched {
        let amount = all.entry(touch.vertex).or_default();
        *amount = amount.max(touch.amount);
    }
    let all = all.into_iter();
    all.map(|(vertex, amount)| Touch { vertex, amount })
        .collect()
}

/// The position of a group, that is added if it is not there.
///
/// # Arguments
///
/// * `groups` - All of them.
/// * `name` - The one to find.
fn group_of(groups: &mut Vec<String>, name: String) -> u32 {
    let known = groups.iter().position(|group| *group == name);
    let position = known.unwrap_or_else(|| {
        groups.push(name);
        groups.len() - 1
    });
    position as u32
}

/// The same mesh with more groups, that have no vertex yet.
///
/// # Arguments
///
/// * `mesh` - What to copy.
/// * `groups` - Those of the mesh, then the new ones.
fn with_groups(mesh: &EditMesh, groups: Vec<String>) -> EditMesh {
    let vertices = 0..mesh.count(Domain::Vertex) as u32;
    let vertices = vertices.map(|vertex| mesh.weights().of(vertex).to_vec());
    let mut mesh = mesh.clone();
    if let Ok(weights) = Weights::new(groups, vertices.collect()) {
        _ = mesh.set_weights(weights);
    }
    mesh
}

/// The vertices on the other side along X for each vertex. There are several where the mesh has
/// some at the same place, and one in the middle is its own.
///
/// # Arguments
///
/// * `points` - Where the vertices are.
fn twins(points: &[Vec3]) -> Vec<Vec<u32>> {
    let largest = points.iter().map(|point| point.abs().max_element());
    let mut near = NearPoints::new(largest.fold(0.0, f32::max) * SAME_PLACE);
    let mut together: Vec<Vec<u32>> = vec![Vec::new(); points.len()];
    for (index, point) in (0..).zip(points) {
        let first = near.find(*point).unwrap_or_else(|| {
            near.insert(*point, index);
            index
        });
        together[first as usize].push(index);
    }
    let others = points.iter().map(|point| point * Vec3::new(-1.0, 1.0, 1.0));
    let others = others.map(|point| near.find(point));
    others
        .map(|first| first.map_or_else(Vec::new, |first| together[first as usize].clone()))
        .collect()
}

/// The vertices that share an edge with each vertex.
///
/// # Arguments
///
/// * `mesh` - What has the edges.
fn neighbours(mesh: &EditMesh) -> Vec<Vec<u32>> {
    let mut around = vec![Vec::new(); mesh.count(Domain::Vertex)];
    for [a, b] in mesh.edges() {
        around[*a as usize].push(*b);
        around[*b as usize].push(*a);
    }
    around
}

#[cfg(test)]
mod tests {
    use super::*;
    use mesh_testing::cube;

    const DRAW: WeightBrush = WeightBrush {
        effect: |sample| sample.chosen,
        weight: 1.0,
        builds_up: false,
    };

    /// A cube of 2 meters where each vertex follows `hip`, and belongs to a group that is not a
    /// bone.
    fn body() -> EditMesh {
        let mut mesh = cube();
        let groups = ["hip", "pinned"].map(str::to_owned).to_vec();
        let one = |group| Weight { group, value: 1.0 };
        let vertices = vec![vec![one(0), one(1)]; mesh.count(Domain::Vertex)];
        let weights = Weights::new(groups, vertices).unwrap();
        mesh.set_weights(weights).unwrap();
        mesh
    }

    /// Paints one mark for a bone.
    ///
    /// # Arguments
    ///
    /// * `bone` - The one that is painted.
    /// * `is_symmetric` - Whether the other side is painted too.
    /// * `marks` - The vertices of each mark, with how much.
    /// * `brush` - What is held.
    fn paint(
        bone: &str,
        is_symmetric: bool,
        marks: &[&[(u32, f32)]],
        brush: &WeightBrush,
    ) -> EditMesh {
        let bones = ["hip", "Leg.L", "Leg.R"].map(str::to_owned).into();
        let target = StrokeTarget {
            bone,
            bones: &bones,
            is_symmetric,
            keeps_sum: true,
        };
        let mut stroke = WeightStroke::new(&body(), &target);
        for mark in marks {
            let touched = mark
                .iter()
                .map(|(vertex, amount)| Touch {
                    vertex: *vertex,
                    amount: *amount,
                })
                .collect::<Vec<_>>();
            stroke.mark(&touched, brush);
        }
        stroke.result().unwrap()
    }

    /// The weight of a vertex, or zero.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What has the weights.
    /// * `vertex` - Which one.
    /// * `group` - Its name.
    fn weight(mesh: &EditMesh, vertex: u32, group: &str) -> f32 {
        let weights = mesh.weights();
        let group = weights.group(group);
        group.map_or(0.0, |group| weights.value(vertex, group))
    }

    #[test]
    fn other_bones_leave_room_for_the_painted_one() {
        let mesh = paint("Leg.L", false, &[&[(0, 0.25)]], &DRAW);
        assert_eq!(weight(&mesh, 0, "Leg.L"), 0.25);
        assert_eq!(weight(&mesh, 0, "hip"), 0.75);
        assert_eq!(weight(&mesh, 0, "pinned"), 1.0);
        assert_eq!(weight(&mesh, 1, "hip"), 1.0);
        let mesh = paint("Leg.L", false, &[&[(0, 1.0)]], &DRAW);
        assert_eq!(mesh.weights().of(0).len(), 2);
    }

    #[test]
    fn a_stroke_only_builds_up_when_asked() {
        let marks: [&[(u32, f32)]; 2] = [&[(0, 0.5)], &[(0, 0.5)]];
        let mesh = paint("Leg.L", false, &marks, &DRAW);
        assert_eq!(weight(&mesh, 0, "Leg.L"), 0.5);
        let brush = WeightBrush {
            builds_up: true,
            ..DRAW
        };
        let mesh = paint("Leg.L", false, &marks, &brush);
        assert_eq!(weight(&mesh, 0, "Leg.L"), 0.75);
    }

    #[test]
    fn the_other_side_gets_the_other_bone() {
        let mesh = paint("Leg.L", true, &[&[(0, 0.5)]], &DRAW);
        let place = mesh.position(0) * Vec3::new(-1.0, 1.0, 1.0);
        let twin = mesh.positions().iter().position(|it| *it == place);
        let twin = twin.unwrap() as u32;
        assert_eq!(weight(&mesh, twin, "Leg.R"), 0.5);
        assert_eq!(weight(&mesh, twin, "Leg.L"), 0.0);
        assert_eq!(weight(&mesh, 0, "Leg.R"), 0.0);
        let remove = WeightBrush {
            weight: 0.0,
            ..DRAW
        };
        let mesh = paint("hip", true, &[&[(0, 1.0)]], &remove);
        assert_eq!([0, twin].map(|it| weight(&mesh, it, "hip")), [0.0; 2]);
    }

    #[test]
    fn nothing_spills_when_the_other_bone_is_not_there() {
        let bones = ["hip", "Leg.L"].map(str::to_owned).into();
        let target = StrokeTarget {
            bone: "Leg.L",
            bones: &bones,
            is_symmetric: true,
            keeps_sum: true,
        };
        let mut stroke = WeightStroke::new(&body(), &target);
        let touch = Touch {
            vertex: 0,
            amount: 1.0,
        };
        stroke.mark(&[touch], &DRAW);
        let mesh = stroke.result().unwrap();
        let painted = (0..8).filter(|vertex| weight(&mesh, *vertex, "Leg.L") > 0.0);
        assert_eq!(painted.collect::<Vec<_>>(), [0]);
    }

    #[test]
    fn vertices_at_the_same_place_are_painted_together_on_the_other_side() {
        let points = [Vec3::X, Vec3::NEG_X, Vec3::X, Vec3::NEG_X, Vec3::Y];
        let expected = [vec![1, 3], vec![0, 2], vec![1, 3], vec![0, 2], vec![4]];
        assert_eq!(twins(&points), expected);
    }

    #[test]
    fn a_brush_can_use_what_is_around() {
        let blur = WeightBrush {
            effect: |sample| sample.around,
            builds_up: true,
            ..DRAW
        };
        let alone = paint("Leg.L", false, &[&[(0, 1.0)]], &DRAW);
        let bones = ["hip", "Leg.L"].map(str::to_owned).into();
        let target = StrokeTarget {
            bone: "Leg.L",
            bones: &bones,
            is_symmetric: false,
            keeps_sum: true,
        };
        let mut stroke = WeightStroke::new(&alone, &target);
        let near = neighbours(&alone)[0][0];
        let touched = [0, near].map(|vertex| Touch {
            vertex,
            amount: 1.0,
        });
        stroke.mark(&touched, &blur);
        let mesh = stroke.result().unwrap();
        assert_eq!(weight(&mesh, 0, "Leg.L"), 0.0);
        assert!((weight(&mesh, near, "Leg.L") - 1.0 / 3.0).abs() < 1e-6);
    }
}
