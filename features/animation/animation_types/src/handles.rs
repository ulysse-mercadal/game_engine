use crate::Key;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use glam::Vec2;

/// Pulls the curve on a side of a key.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct Handle {
    pub kind: HandleKind,
    /// From the key: a number of frames, then a value.
    pub offset: Vec2,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[reflect(Default)]
pub enum HandleKind {
    /// Goes anywhere.
    Free,
    /// Stays in line with the other one.
    Aligned,
    /// Points to the next key.
    Vector,
    /// Makes the curve smooth.
    Auto,
    /// The same, but the curve never goes past the keys.
    #[default]
    AutoClamped,
}

impl HandleKind {
    pub const ALL: [Self; 5] = [
        Self::Free,
        Self::Aligned,
        Self::Vector,
        Self::Auto,
        Self::AutoClamped,
    ];

    /// What a handle becomes once the user moved it.
    pub fn once_moved(self) -> Self {
        match self {
            Self::Vector => Self::Free,
            Self::Auto | Self::AutoClamped => Self::Aligned,
            kind => kind,
        }
    }

    fn is_auto(self) -> bool {
        matches!(self, Self::Auto | Self::AutoClamped)
    }
}

/// Part of a segment that a computed handle covers. The value then changes evenly along it.
const REACH: f32 = 1.0 / 3.0;
/// In frames, for the first and the last key, which have nothing on a side.
const ALONE: f32 = 8.0 * REACH;

/// Computes the handles that depend on the neighbors.
///
/// # Arguments
///
/// * `keys` - The keys of a curve, sorted.
/// * `goes_on` - Whether the curve keeps its direction at its ends, which are flat otherwise.
pub fn update(keys: &mut [Key], goes_on: bool) {
    let points: Vec<_> = keys.iter().map(Key::point).collect();
    for (index, key) in keys.iter_mut().enumerate() {
        let before = index.checked_sub(1).map(|before| points[before]);
        let after = points.get(index + 1).copied();
        update_key(key, before, after, goes_on);
    }
}

/// Computes the handles of one key.
///
/// Both sides of a smooth key have the same slope. At an end, a handle that points to
/// its neighbor goes on in the same direction. A handle never leaves its side, or the
/// curve would go back in time.
///
/// # Arguments
///
/// * `key` - The key.
/// * `before` - The point of the key before, if there is one.
/// * `after` - The point of the key after, if there is one.
/// * `goes_on` - Whether the curve keeps its direction at its ends.
fn update_key(key: &mut Key, before: Option<Vec2>, after: Option<Vec2>, goes_on: bool) {
    let point = key.point();
    let to_before = before.map(|before| before - point);
    let to_after = after.map(|after| after - point);
    let clamped = [key.left, key.right].map(|it| it.kind == HandleKind::AutoClamped);
    let slope = match (to_before, to_after) {
        (Some(before), Some(after)) => slope(before, after, clamped.contains(&true)),
        (Some(only), None) | (None, Some(only)) if goes_on => slope_of(only),
        _ => 0.0,
    };
    for (handle, neighbor, other, side) in [
        (&mut key.left, to_before, to_after, -1.0),
        (&mut key.right, to_after, to_before, 1.0),
    ] {
        let length = neighbor.map_or(ALONE, |it| it.x.abs() * REACH);
        match handle.kind {
            HandleKind::Vector => {
                let goal = neighbor.or(other.map(|other| -other));
                handle.offset = goal.map_or(Vec2::new(side * length, 0.0), |it| it * REACH);
            }
            kind if kind.is_auto() => handle.offset = Vec2::new(1.0, slope) * side * length,
            _ => {}
        }
        handle.offset.x = (handle.offset.x * side).max(0.0) * side;
    }
    align(key);
}

/// How much a line goes up for each frame. Zero for a vertical one.
///
/// # Arguments
///
/// * `offset` - From one point of the line to another.
fn slope_of(offset: Vec2) -> f32 {
    match offset.x == 0.0 {
        true => 0.0,
        false => offset.y / offset.x,
    }
}

/// How much a smooth curve goes up for each frame at a key.
///
/// # Arguments
///
/// * `before` - From the key to the one before.
/// * `after` - From the key to the one after.
/// * `is_clamped` - Whether the curve stays between the values of the keys. It is then flat at a key that is higher or lower than both, and never so steep that a handle goes past the value of the neighbor.
fn slope(before: Vec2, after: Vec2, is_clamped: bool) -> f32 {
    let slope = slope_of(after - before);
    let (left, right) = (slope_of(before), slope_of(after));
    if !is_clamped {
        slope
    } else if left * right <= 0.0 {
        0.0
    } else {
        let most = left.abs().min(right.abs()) / REACH;
        slope.clamp(-most, most)
    }
}

/// Puts an aligned handle in line with one that was computed. If both are aligned, the
/// left one follows the right one, because they may not have been in line until now.
///
/// # Arguments
///
/// * `key` - The key.
fn align(key: &mut Key) {
    let is_aligned = |handle: Handle| handle.kind == HandleKind::Aligned;
    match (is_aligned(key.left), is_aligned(key.right)) {
        (true, false) => key.left.offset = opposite(key.right.offset, key.left.offset),
        (false, true) => key.right.offset = opposite(key.left.offset, key.right.offset),
        (true, true) => key.left.offset = opposite(key.right.offset, key.left.offset),
        _ => {}
    }
}

/// A handle in line with another one, on the other side of the key. It covers as many
/// frames as before.
///
/// # Arguments
///
/// * `handle` - The other handle.
/// * `old` - The handle as it was. It stays so if the other one is vertical.
pub fn opposite(handle: Vec2, old: Vec2) -> Vec2 {
    if handle.x == 0.0 {
        return old;
    }
    Vec2::new(old.x, handle.y / handle.x * old.x)
}
