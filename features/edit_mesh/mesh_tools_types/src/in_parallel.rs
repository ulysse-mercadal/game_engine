use std::num::NonZero;
use std::thread;

/// Computes the values of a list, several at once.
///
/// # Arguments
///
/// * `count` - How many there are.
/// * `compute` - Gives each one, from its place in the list.
///
/// # Panics
///
/// Panics if `compute` does.
pub fn in_parallel<T: Send>(count: usize, compute: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = thread::available_parallelism().map_or(1, NonZero::get);
    let size = count.div_ceil(threads).max(1);
    let mut values: Vec<_> = (0..count).map(|_| None).collect();
    thread::scope(|scope| {
        for (part, values) in values.chunks_mut(size).enumerate() {
            let compute = &compute;
            scope.spawn(move || {
                for (index, value) in values.iter_mut().enumerate() {
                    *value = Some(compute(part * size + index));
                }
            });
        }
    });
    values.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_stay_in_order() {
        for count in [0, 1, 7, 100] {
            let expected: Vec<_> = (0..count).map(|index| index * 2).collect();
            assert_eq!(in_parallel(count, |index| index * 2), expected);
        }
    }
}
