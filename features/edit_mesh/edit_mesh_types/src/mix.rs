use std::ops::{Add, Mul};

/// The elements that a new one is made from, and how much each one counts. Every attribute of
/// the new element follows from it, whatever it means, so tools do not have to know them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mix(Parts);

/// Most elements are made from one or two others, which need no allocation.
#[derive(Clone, Debug, Default, PartialEq)]
enum Parts {
    #[default]
    Nothing,
    One(u32),
    Two([(u32, f32); 2]),
    Many(Vec<(u32, f32)>),
}

impl Mix {
    /// Made from nothing: attributes get their default value.
    pub fn nothing() -> Self {
        Self::default()
    }

    /// The same as another element.
    ///
    /// # Arguments
    ///
    /// * `index` - The other element.
    pub fn copy(index: u32) -> Self {
        Self(Parts::One(index))
    }

    /// Between two elements, `first` when `amount` is 0 and `second` when it is 1.
    ///
    /// # Arguments
    ///
    /// * `first` - The element at 0.
    /// * `second` - The element at 1.
    /// * `amount` - How far to go from the first to the second.
    pub fn between(first: u32, second: u32, amount: f32) -> Self {
        Self(Parts::Two([(first, 1.0 - amount), (second, amount)]))
    }

    /// The middle of several elements. The same as [`nothing`](Self::nothing) if there
    /// are none.
    ///
    /// # Arguments
    ///
    /// * `elements` - The elements.
    pub fn average(elements: impl IntoIterator<Item = u32>) -> Self {
        Self::weighted(elements.into_iter().map(|index| (index, 1.0)))
    }

    /// Several elements, each with a weight. They do not need to add up to one. Only
    /// the first element counts if they add up to zero, and it is the same as
    /// [`nothing`](Self::nothing) without any element.
    ///
    /// # Arguments
    ///
    /// * `elements` - The elements with their weights.
    pub fn weighted(elements: impl IntoIterator<Item = (u32, f32)>) -> Self {
        let mut parts: Vec<_> = elements.into_iter().collect();
        let total: f32 = parts.iter().map(|(_, weight)| weight).sum();
        if parts.is_empty() {
            return Self::nothing();
        }
        if total.abs() < f32::EPSILON {
            return Self::copy(parts[0].0);
        }
        parts.iter_mut().for_each(|(_, weight)| *weight /= total);
        Self(Parts::Many(parts))
    }

    /// Several mixes as one, each with a weight.
    ///
    /// # Arguments
    ///
    /// * `mixes` - The mixes with their weights.
    pub fn blend(mixes: impl IntoIterator<Item = (Self, f32)>) -> Self {
        let parts = mixes.into_iter().flat_map(|(mix, weight)| {
            let parts: Vec<_> = mix.parts().collect();
            parts
                .into_iter()
                .map(move |(index, part)| (index, part * weight))
        });
        Self::weighted(parts)
    }

    /// The element that this is a copy of. `None` if it is made from several, or from nothing.
    pub fn copied(&self) -> Option<u32> {
        match self.0 {
            Parts::One(index) => Some(index),
            _ => None,
        }
    }

    /// The elements, with weights that add up to one.
    pub fn parts(&self) -> impl Iterator<Item = (u32, f32)> + '_ {
        let (one, more) = match &self.0 {
            Parts::Nothing => (None, &[][..]),
            Parts::One(index) => (Some((*index, 1.0)), &[][..]),
            Parts::Two(parts) => (None, &parts[..]),
            Parts::Many(parts) => (None, &parts[..]),
        };
        one.into_iter().chain(more.iter().copied())
    }

    /// The element that counts the most, the first of them if several do. `None` if it
    /// is made from nothing.
    pub fn heaviest(&self) -> Option<usize> {
        let heaviest = self.parts().reduce(|best, part| match part.1 > best.1 {
            true => part,
            false => best,
        });
        heaviest.map(|(index, _)| index as usize)
    }

    /// Adds up the values of the elements, each one multiplied by its part. A copy of
    /// an element has exactly its value.
    ///
    /// # Arguments
    ///
    /// * `value` - Gives the value of each element.
    pub fn sum<T>(&self, value: impl Fn(usize) -> T) -> T
    where
        T: Default + Add<Output = T> + Mul<f32, Output = T>,
    {
        if let Parts::One(index) = self.0 {
            return value(index as usize);
        }
        let parts = self.parts();
        parts.fold(T::default(), |sum, (index, weight)| {
            sum + value(index as usize) * weight
        })
    }
}
