use crate::{EditMeshError, Mix};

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

    /// Zero for a vertex that is not in the group.
    pub fn value(&self, vertex: u32, group: u32) -> f32 {
        let weights = self.of(vertex);
        let position = weights.binary_search_by_key(&group, |it| it.group);
        position.map_or(0.0, |position| weights[position].value)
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
