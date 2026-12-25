use crate::entity::Entity;

const BITS: usize = u64::BITS as usize;

/// Remembers which components each entity has, so a despawn only touches those.
#[derive(Default)]
pub struct ComponentMasks {
    words: Vec<u64>,
    words_per_entity: usize,
}

impl ComponentMasks {
    /// Remembers that an entity has a component.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `component` - Index of the component.
    pub fn set(&mut self, entity: Entity, component: usize) {
        self.reserve_component(component);
        let start = entity.index() as usize * self.words_per_entity;
        let end = start + self.words_per_entity;
        if end > self.words.len() {
            self.words.resize(end, 0);
        }
        self.words[start + component / BITS] |= 1 << (component % BITS);
    }

    /// Remembers that an entity does not have a component anymore.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `component` - Index of the component.
    pub fn unset(&mut self, entity: Entity, component: usize) {
        let word = entity.index() as usize * self.words_per_entity + component / BITS;
        if component / BITS < self.words_per_entity
            && let Some(word) = self.words.get_mut(word)
        {
            *word &= !(1 << (component % BITS));
        }
    }

    /// Components of an entity, in registration order.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn components(&self, entity: Entity) -> Vec<usize> {
        let start = entity.index() as usize * self.words_per_entity;
        let words = self
            .words
            .get(start..start + self.words_per_entity)
            .unwrap_or_default();
        words
            .iter()
            .enumerate()
            .flat_map(|(position, word)| set_bits(*word).map(move |bit| position * BITS + bit))
            .collect()
    }

    /// Makes room for a component in the mask of every entity.
    ///
    /// # Arguments
    ///
    /// * `component` - Index of the component.
    fn reserve_component(&mut self, component: usize) {
        let needed = component / BITS + 1;
        if needed <= self.words_per_entity {
            return;
        }
        if self.words_per_entity > 0 {
            self.words = self
                .words
                .chunks(self.words_per_entity)
                .flat_map(|words| {
                    let padding = needed - words.len();
                    words.iter().copied().chain(std::iter::repeat_n(0, padding))
                })
                .collect();
        }
        self.words_per_entity = needed;
    }
}

/// Positions of the bits that are set, from the lowest.
///
/// # Arguments
///
/// * `word` - The bits.
fn set_bits(mut word: u64) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        if word == 0 {
            return None;
        }
        let bit = word.trailing_zeros() as usize;
        word &= word - 1;
        Some(bit)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_survive_growing_past_64_components() {
        let mut masks = ComponentMasks::default();
        let (a, b) = (Entity::new(0, 0), Entity::new(1, 0));
        masks.set(a, 3);
        masks.set(b, 63);
        masks.set(b, 130);

        assert_eq!(masks.components(a), [3]);
        assert_eq!(masks.components(b), [63, 130]);

        masks.unset(b, 63);
        assert_eq!(masks.components(b), [130]);
        assert!(masks.components(Entity::new(9, 0)).is_empty());
    }
}
