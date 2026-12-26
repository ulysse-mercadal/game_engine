//! Finds which objects are behind others, to leave them out.

mod depths;
mod tile;

pub use depths::Depths;

use glam::{Mat4, Vec3};
use render_api::Viewpoint;
use scene_render_types::{Batch, Sharpness, Sphere};
use scene_types::Transparency;
use std::cmp::Ordering;
use std::ops::Range;

/// With fewer objects, there is not much to leave out.
const FEWEST_OBJECTS: usize = 32;
/// How many objects can hide the others.
const MOST_OCCLUDERS: usize = 64;
/// How many triangles they can have together.
const MOST_TRIANGLES: usize = 16_384;
/// An object whose radius is less than this part of its distance, or of the width of a plan, does not hide much.
const SMALLEST: f32 = 0.05;

/// An object that can hide others.
struct Candidate<'a> {
    positions: &'a [Vec3],
    triangles: &'a [[u32; 3]],
    batch: &'a Batch,
    instance: usize,
    /// How large it is on the image.
    size: f32,
}

/// What the eye may see.
pub struct Seen<'a> {
    pub eye: &'a Viewpoint,
    /// Of the image, in pixels.
    pub size: [u32; 2],
    pub batches: &'a [Batch],
    /// Around every instance.
    pub bounds: &'a [Sphere],
    /// Which version of its mesh each instance shows. The last ones can be left out.
    pub levels: &'a [u8],
}

/// Draws the largest objects on the processor, to know what is behind them. `None` if that is not worth it.
///
/// # Arguments
///
/// * `seen` - What the eye may see.
/// * `place` - Gives the place of an instance.
pub fn draw(seen: &Seen, place: impl Fn(usize) -> Mat4) -> Option<Depths> {
    let visible = seen.batches.iter().flat_map(|batch| &batch.visible);
    if visible.map(|it| it.len()).sum::<usize>() < FEWEST_OBJECTS {
        return None;
    }
    let chosen = choose(seen);
    if chosen.is_empty() {
        return None;
    }
    let mut depths = Depths::new(seen.eye, seen.size);
    let mut triangles = 0;
    for it in chosen {
        if depths.is_long() {
            break;
        }
        let is_too_heavy = triangles + it.triangles.len() > MOST_TRIANGLES;
        if is_too_heavy || depths.hides(seen.bounds[it.instance]) {
            continue;
        }
        triangles += it.triangles.len();
        let sides = (it.batch.mirrored, it.batch.material.double_sided);
        depths.draw((it.positions, it.triangles), place(it.instance), sides);
    }
    Some(depths)
}

/// The objects that hide the most, starting with the largest.
///
/// # Arguments
///
/// * `seen` - What the eye may see.
fn choose<'a>(seen: &Seen<'a>) -> Vec<Candidate<'a>> {
    let sharpness = Sharpness::new(seen.eye, seen.size[1], Default::default());
    let mut all = Vec::new();
    let batches = seen.batches.iter();
    let hides = |it: &&Batch| it.material.transparency == Transparency::None;
    for batch in batches.filter(hides) {
        let Some(shape) = batch.mesh.occluder.as_deref() else {
            continue;
        };
        let instances = batch.visible.iter().cloned().flatten();
        all.extend(instances.filter_map(|instance| {
            let instance = instance as usize;
            let size = sharpness.size(seen.bounds[instance]);
            let level = seen.levels.get(instance).copied().unwrap_or(0);
            let triangles = shape.triangles(level).filter(|_| size > SMALLEST)?;
            Some(Candidate {
                positions: &shape.positions,
                triangles,
                batch,
                instance,
                size,
            })
        }));
    }
    let largest = |a: &Candidate, b: &Candidate| -> Ordering { b.size.total_cmp(&a.size) };
    if all.len() > MOST_OCCLUDERS {
        all.select_nth_unstable_by(MOST_OCCLUDERS, largest);
        all.truncate(MOST_OCCLUDERS);
    }
    all.sort_by(largest);
    all
}

/// The instances that nothing hides, among some of them.
///
/// # Arguments
///
/// * `depths` - What hides the others.
/// * `bounds` - Around every instance.
/// * `visible` - Those to choose from.
pub fn shown<'a>(
    depths: &'a Depths,
    bounds: &'a [Sphere],
    visible: &'a [Range<u32>],
) -> impl Iterator<Item = u32> + 'a {
    let instances = visible.iter().cloned().flatten();
    instances.filter(|it| !depths.hides(bounds[*it as usize]))
}
