use crate::{EditMeshError, Mix};
use std::collections::BTreeMap;

/// How much each vertex belongs to each group. A group that has the name of a bone follows it.
///
/// A vertex can be in any number of groups, and its weights do not need to add up to one: who
/// moves the vertices divides by the total.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Weights {
    pub(crate) groups: Vec<String>,
    /// For each vertex, sorted by group. Empty when no vertex is in a group.
    pub(crate) vertices: Vec<Vec<Weight>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weight {
    /// Position in [`Weights::groups`].
    pub group: u32,
    pub value: f32,
}

impl Weights {
    /// `vertices` has the weights of each vertex, in any order. The last one wins if a group is
    /// there twice.
    pub fn new(groups: Vec<String>, vertices: Vec<Vec<Weight>>) -> Result<Self, EditMeshError> {
        let mut weights = Self { groups, vertices };
        for (index, vertex) in weights.vertices.iter_mut().enumerate() {
            let groups = weights.groups.len();
            if vertex.iter().any(|it| it.group as usize >= groups) {
                return Err(EditMeshError::UnknownGroup(index));
            }
            vertex.reverse();
            vertex.sort_by_key(|it| it.group);
            vertex.dedup_by_key(|it| it.group);
        }
        Ok(weights)
    }

    pub fn groups(&self) -> &[String] {
        &self.groups
    }

    pub fn group(&self, name: &str) -> Option<u32> {
        let position = self.groups.iter().position(|group| group == name);
        position.map(|position| position as u32)
    }

    /// Those of a vertex, sorted by group.
    pub fn of(&self, vertex: u32) -> &[Weight] {
        let weights = self.vertices.get(vertex as usize);
        weights.map_or(&[], Vec::as_slice)
    }

    /// About how much memory they take.
    pub(crate) fn bytes(&self) -> usize {
        let vertices = self.vertices.iter();
        let vertices = vertices.map(|it| size_of_val(it) + size_of_val(it.as_slice()));
        vertices.sum()
    }

    /// Zero for a vertex that is not in the group.
    pub fn value(&self, vertex: u32, group: u32) -> f32 {
        let weights = self.of(vertex);
        let position = weights.binary_search_by_key(&group, |it| it.group);
        position.map_or(0.0, |position| weights[position].value)
    }

    /// The same weights in other groups. Those that go in the same one are added up.
    ///
    /// # Arguments
    ///
    /// * `groups` - the new ones
    /// * `target` - gives the new name of a group. Its weights are lost if this name is not in
    ///   `groups`, or if there is none
    pub fn moved_to(&self, groups: Vec<String>, target: impl Fn(&str) -> Option<String>) -> Self {
        let places = self.groups.iter().map(|name| {
            let name = target(name)?;
            groups.iter().position(|group| *group == name)
        });
        let places: Vec<_> = places.collect();
        let vertices = self.vertices.iter().map(|weights| {
            let mut moved: BTreeMap<u32, f32> = BTreeMap::new();
            for weight in weights {
                if let Some(place) = places[weight.group as usize] {
                    *moved.entry(place as u32).or_default() += weight.value;
                }
            }
            let moved = moved.into_iter();
            moved
                .map(|(group, value)| Weight { group, value })
                .collect()
        });
        let vertices = vertices.collect();
        Self { groups, vertices }
    }

    pub(crate) fn mixed(&self, mixes: &[Mix]) -> Self {
        let vertices = match self.vertices.is_empty() {
            true => Vec::new(),
            false => mixes.iter().map(|mix| self.mix(mix)).collect(),
        };
        Self {
            groups: self.groups.clone(),
            vertices,
        }
    }

    fn mix(&self, mix: &Mix) -> Vec<Weight> {
        let mut mixed: Vec<Weight> = Vec::new();
        for (vertex, amount) in mix.parts() {
            for Weight { group, value } in self.of(vertex) {
                let value = value * amount;
                match mixed.binary_search_by_key(group, |it| it.group) {
                    Ok(position) => mixed[position].value += value,
                    Err(position) => mixed.insert(
                        position,
                        Weight {
                            group: *group,
                            value,
                        },
                    ),
                }
            }
        }
        mixed
    }
}
