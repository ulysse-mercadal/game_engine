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
    /// Weights for the vertices of a mesh.
    ///
    /// # Arguments
    ///
    /// * `groups` - The name of each group.
    /// * `vertices` - The weights of each vertex, in any order. The last one wins if a
    ///   group is there twice.
    ///
    /// # Errors
    ///
    /// Fails if a vertex uses a group that is not there.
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

    /// The name of each group.
    pub fn groups(&self) -> &[String] {
        &self.groups
    }

    /// The number of the group that has this name, if there is one.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the group.
    pub fn group(&self, name: &str) -> Option<u32> {
        let position = self.groups.iter().position(|group| group == name);
        position.map(|position| position as u32)
    }

    /// The weights of a vertex, sorted by group. Empty if it is in no group, or if
    /// there is no such vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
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

    /// How much a group pulls a vertex. Zero if the vertex is not in the group.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    /// * `group` - The number of the group.
    pub fn value(&self, vertex: u32, group: u32) -> f32 {
        self.find(vertex, group).unwrap_or(0.0)
    }

    /// How much a group pulls a vertex, or `None` if the vertex is not in the group.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    /// * `group` - The number of the group.
    pub fn find(&self, vertex: u32, group: u32) -> Option<f32> {
        let weights = self.of(vertex);
        let position = weights.binary_search_by_key(&group, |it| it.group);
        position.ok().map(|position| weights[position].value)
    }

    /// The same weights, with other ones for a group. It is added if it is not there.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the group.
    /// * `values` - The weight of every vertex, or `None` for those that are not in the group.
    #[must_use]
    pub fn with_group(&self, name: &str, values: impl IntoIterator<Item = Option<f32>>) -> Self {
        let mut groups = self.groups.clone();
        let group = self.group(name).unwrap_or_else(|| {
            groups.push(name.to_owned());
            groups.len() as u32 - 1
        });
        let vertices = (0..).zip(values).map(|(vertex, value)| {
            let others = self.of(vertex).iter().copied();
            let mut weights: Vec<_> = others.filter(|it| it.group != group).collect();
            let place = weights.partition_point(|it| it.group < group);
            if let Some(value) = value {
                weights.insert(place, Weight { group, value });
            }
            weights
        });
        let vertices = vertices.collect();
        Self { groups, vertices }
    }

    /// The same weights in other groups. Those that go in the same one are added up.
    ///
    /// # Arguments
    ///
    /// * `groups` - The new ones.
    /// * `target` - Gives the new name of a group. Its weights are lost if this name is not in
    ///   `groups`, or if there is none.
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

    /// The weights of new vertices. The groups stay the same.
    ///
    /// # Arguments
    ///
    /// * `mixes` - The vertices that each new one is made from.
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

    /// The weights of one new vertex, sorted by group.
    ///
    /// # Arguments
    ///
    /// * `mix` - The vertices that it is made from.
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
