//! Finds which objects are behind others, to leave them out.

mod depths;

use depths::Depths;
use glam::Mat4;
use render_api::Viewpoint;
use scene_render_types::{Batch, Occluder, Sharpness, Sphere};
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
    shape: &'a Occluder,
    batch: &'a Batch,
    instance: usize,
    /// How large it is on the image.
    size: f32,
}

/// Draws the largest objects on the processor, to know what is behind them. `None` if that is not worth it.
///
/// # Arguments
///
/// * `eye` - Where the scene is seen from.
/// * `size` - Of the image, in pixels.
/// * `batches` - What the eye may see.
/// * `bounds` - Around every instance.
/// * `place` - Gives the place of an instance.
pub fn draw(
    eye: &Viewpoint,
    size: [u32; 2],
    batches: &[Batch],
    bounds: &[Sphere],
    place: impl Fn(usize) -> Mat4,
) -> Option<Depths> {
    let visible = batches.iter().flat_map(|batch| &batch.visible);
    if visible.map(|it| it.len()).sum::<usize>() < FEWEST_OBJECTS {
        return None;
    }
    let chosen = choose(eye, size, batches, bounds);
    if chosen.is_empty() {
        return None;
    }
    let mut depths = Depths::new(eye, size);
    let mut triangles = 0;
    for it in chosen {
        if depths.seems_to_hide(bounds[it.instance]) {
            continue;
        }
        triangles += it.shape.triangles.len();
        if triangles > MOST_TRIANGLES {
            break;
        }
        let sides = (it.batch.mirrored, it.batch.material.double_sided);
        depths.draw(it.shape, place(it.instance), sides);
    }
    depths.finish();
    Some(depths)
}

/// The objects that hide the most, starting with the largest.
///
/// # Arguments
///
/// * `eye` - Where the scene is seen from.
/// * `size` - Of the image, in pixels.
/// * `batches` - What the eye may see.
/// * `bounds` - Around every instance.
fn choose<'a>(
    eye: &Viewpoint,
    size: [u32; 2],
    batches: &'a [Batch],
    bounds: &[Sphere],
) -> Vec<Candidate<'a>> {
    let sharpness = Sharpness::new(eye, size[1], Default::default());
    let mut all = Vec::new();
    for batch in batches.iter().filter(|it| it.material.is_opaque) {
        let Some(shape) = batch.mesh.occluder.as_deref() else {
            continue;
        };
        let instances = batch.visible.iter().cloned().flatten();
        all.extend(instances.filter_map(|instance| {
            let instance = instance as usize;
            let size = sharpness.size(bounds[instance]);
            let is_useful =
                size > SMALLEST && sharpness.accepts(shape.error, &batch.mesh, bounds[instance]);
            is_useful.then_some(Candidate {
                shape,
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
