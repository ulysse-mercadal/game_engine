use crate::entity::Entity;
use crate::storage::Column;
use std::ptr::NonNull;

/// What a query knows about the order of the storages it reads.
///
/// The members of a group come first in the storage of each of its components, in
/// the same order. On these rows, a query limited to a single group needs neither
/// lookups nor checks.
#[derive(Clone, Copy)]
pub struct Layout {
    group: Option<GroupRows>,
    /// Whether every component read by the query belongs to `group`.
    is_uniform: bool,
}

#[derive(Clone, Copy)]
struct GroupRows {
    id: u64,
    entities: NonNull<[Entity]>,
    /// Number of components in the group.
    size: usize,
    /// Components of the group that an entity needs to match, one bit each.
    required: u32,
}

impl Layout {
    /// For a term that reads no component.
    pub const NEUTRAL: Self = Self {
        group: None,
        is_uniform: true,
    };

    /// For a term that must look at each entity.
    pub const UNKNOWN: Self = Self {
        group: None,
        is_uniform: false,
    };

    /// For a term that needs the component of this column.
    ///
    /// # Arguments
    ///
    /// * `column` - The storage, if there is one.
    pub fn of_column<T>(column: Option<&Column<T>>) -> Self {
        let Some((group, members)) = column.and_then(Column::members) else {
            return Self::UNKNOWN;
        };
        Self {
            group: Some(GroupRows {
                id: group.id,
                entities: NonNull::from(members),
                size: group.size,
                required: 1 << group.position,
            }),
            is_uniform: true,
        }
    }

    /// The same term, for entities that may also lack the component.
    pub fn optional(mut self) -> Self {
        if let Some(group) = &mut self.group {
            group.required = 0;
        }
        self
    }

    /// Layout of a query that needs both.
    ///
    /// # Arguments
    ///
    /// * `other` - Layout of the other part.
    pub fn and(self, other: Self) -> Self {
        let is_uniform = self.is_uniform && other.is_uniform;
        match (self.group, other.group) {
            (Some(mut group), Some(same)) if group.id == same.id => {
                group.required |= same.required;
                Self {
                    group: Some(group),
                    is_uniform,
                }
            }
            (Some(_), Some(_)) => Self {
                group: self.larger_requirement(other).group,
                is_uniform: false,
            },
            (group, other) => Self {
                group: group.or(other),
                is_uniform,
            },
        }
    }

    /// Entities of the group, if every match is among them.
    pub fn members(&self) -> Option<NonNull<[Entity]>> {
        let group = self.group?;
        (group.required.count_ones() as usize == group.size).then_some(group.entities)
    }

    /// Number of rows at the start of each storage that need no lookup.
    pub fn aligned_rows(&self) -> usize {
        match self.group {
            Some(group) if self.is_uniform => group.entities.len(),
            _ => 0,
        }
    }

    /// Only one group can guide a query: prefer the one it needs the most of.
    ///
    /// # Arguments
    ///
    /// * `other` - Layout of the other part.
    fn larger_requirement(self, other: Self) -> Self {
        let missing = |layout: &Self| {
            let group = layout.group;
            group.map(|group| group.size - group.required.count_ones() as usize)
        };
        if missing(&other) < missing(&self) {
            other
        } else {
            self
        }
    }
}
