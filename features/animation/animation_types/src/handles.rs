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

/// Computes the handles that depend on the neighbors. `goes_on` keeps the direction of the curve
/// at its ends, which are flat otherwise.
pub fn update(keys: &mut [Key], goes_on: bool) {
    let points: Vec<_> = keys.iter().map(Key::point).collect();
    for (index, key) in keys.iter_mut().enumerate() {
        let before = index.checked_sub(1).map(|before| points[before]);
        let after = points.get(index + 1).copied();
        update_key(key, before, after, goes_on);
    }
}

fn update_key(key: &mut Key, before: Option<Vec2>, after: Option<Vec2>, goes_on: bool) {
    let point = key.point();
    let to_before = before.map(|before| before - point);
    let to_after = after.map(|after| after - point);
    let clamped = [key.left, key.right].map(|it| it.kind == HandleKind::AutoClamped);
    // Both sides of a smooth key have the same slope.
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
                // At an end, it goes on in the same direction.
                let goal = neighbor.or(other.map(|other| -other));
                handle.offset = goal.map_or(Vec2::new(side * length, 0.0), |it| it * REACH);
            }
            kind if kind.is_auto() => handle.offset = Vec2::new(1.0, slope) * side * length,
            _ => {}
        }
        // It stays on its side, or the curve would go back in time.
        handle.offset.x = (handle.offset.x * side).max(0.0) * side;
    }
    align(key);
}

fn slope_of(offset: Vec2) -> f32 {
    match offset.x == 0.0 {
        true => 0.0,
        false => offset.y / offset.x,
    }
}

fn slope(before: Vec2, after: Vec2, is_clamped: bool) -> f32 {
    let slope = slope_of(after - before);
    let (left, right) = (slope_of(before), slope_of(after));
    if !is_clamped {
        slope
    } else if left * right <= 0.0 {
        // The key is higher or lower than both.
        0.0
    } else {
        // Three times is where a handle reaches the value of the neighbor.
        let most = left.abs().min(right.abs()) / REACH;
        slope.clamp(-most, most)
    }
}

/// Puts an aligned handle in line with one that was computed.
fn align(key: &mut Key) {
    let is_aligned = |handle: Handle| handle.kind == HandleKind::Aligned;
    match (is_aligned(key.left), is_aligned(key.right)) {
        (true, false) => key.left.offset = opposite(key.right.offset, key.left.offset),
        (false, true) => key.right.offset = opposite(key.left.offset, key.right.offset),
        // They may not have been until now.
        (true, true) => key.left.offset = opposite(key.right.offset, key.left.offset),
        _ => {}
    }
}

/// In line with a handle, on the other side of the key, over as many frames as `old`.
pub fn opposite(handle: Vec2, old: Vec2) -> Vec2 {
    if handle.x == 0.0 {
        return old;
    }
    Vec2::new(old.x, handle.y / handle.x * old.x)
}
