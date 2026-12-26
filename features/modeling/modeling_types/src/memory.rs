use std::fmt::{Debug, Formatter, Result};
use std::sync::{Arc, Mutex, PoisonError};

/// What was computed the last time, in a field of a modifier or of anything else that is copied before
/// it is used. The copies share it. It changes nothing in what the modifier does, so all of them are
/// equal. The field has to be left out of what is saved, with `#[reflect(ignore)]`.
pub struct Memory<T>(Arc<Mutex<Option<Arc<T>>>>);

impl<T> Memory<T> {
    /// Gives what is there, or computes it again.
    ///
    /// # Arguments
    ///
    /// * `is_right` - Whether what is there can still be used.
    /// * `compute` - Gives it.
    pub fn get_or(&self, is_right: impl Fn(&T) -> bool, compute: impl FnOnce() -> T) -> Arc<T> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let known = kept.clone().filter(|known| is_right(known));
        let known = known.unwrap_or_else(|| Arc::new(compute()));
        *kept = Some(known.clone());
        known
    }

    /// Takes what another one has, if there is nothing here.
    ///
    /// # Arguments
    ///
    /// * `other` - The other one.
    pub fn take_from(&self, other: &Self) {
        if Arc::ptr_eq(&self.0, &other.0) {
            return;
        }
        let known = other
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.is_none() {
            *kept = known;
        }
    }
}

impl<T> Default for Memory<T> {
    fn default() -> Self {
        Self(Arc::default())
    }
}

impl<T> Clone for Memory<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> PartialEq for Memory<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl<T> Debug for Memory<T> {
    fn fmt(&self, formatter: &mut Formatter) -> Result {
        formatter.write_str(std::any::type_name::<Self>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_share_what_was_computed() {
        let memory = Memory::default();
        let copy = memory.clone();
        assert_eq!(*memory.get_or(|_| true, || 3), 3);
        assert_eq!(*copy.get_or(|value| *value == 3, || 4), 3);
        assert_eq!(*copy.get_or(|value| *value == 4, || 4), 4);
        assert_eq!(*memory.get_or(|_| true, || 5), 4);
        let other = Memory::default();
        other.take_from(&memory);
        assert_eq!(*other.get_or(|_| true, || 6), 4);
    }
}
