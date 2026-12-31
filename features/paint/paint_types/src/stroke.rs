use crate::{Blend, BrushPath, Canvas, Dab, Effect, Falloff, Pixels, Sample, Seams, Touched};
use glam::{UVec2, Vec2, Vec4};
use material_types::Patch;
use scene_types::Area;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Side of the squares that changes are gathered in, in pixels.
const TILE: u32 = 64;

/// What the user holds during a stroke. It may change from a frame to another.
#[derive(Clone, Copy)]
pub struct Brush {
    pub effect: Effect,
    pub blend: Blend,
    pub falloff: Falloff,
    /// See [`Sample::color`].
    pub color: Vec4,
    /// On the screen, in points.
    pub radius: f32,
    /// From 0 to 1.
    pub strength: f32,
    /// Distance between two dabs, as a part of the width of the brush.
    pub spacing: f32,
    /// Whether passing twice at the same place paints more. Otherwise the whole stroke is like
    /// a single dab.
    pub builds_up: bool,
    /// Red, green, blue and alpha.
    pub channels: [bool; 4],
    /// See [`Sample::source`].
    pub source: Option<Vec2>,
}

/// A mark that goes on for as long as the user holds the mouse.
pub struct Stroke {
    before: Pixels,
    pixels: Pixels,
    seams: Arc<Seams>,
    /// The strongest that the brush was on each pixel, when it does not build up.
    strongest: Vec<f32>,
    /// For the current dab, the position of each pixel in the list of those it touches, plus 1.
    positions: Vec<u32>,
    path: BrushPath,
    /// Squares that changed since [`take_changes`](Self::take_changes), and since the start.
    recent: BTreeSet<[u32; 2]>,
    /// The last one of them. Pixels that follow each other are often in the same.
    last_tile: Option<[u32; 2]>,
    changed: BTreeSet<[u32; 2]>,
    /// How much the canvases went through for the dabs, and the most that they may.
    work: u64,
    most_work: u64,
}

/// What a stroke did, to undo it and to do it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    pub before: Vec<Patch>,
    pub after: Vec<Patch>,
}

impl Stroke {
    /// Starts a stroke, that has not painted anything yet.
    ///
    /// # Arguments
    ///
    /// * `pixels` - The image as it is.
    /// * `seams` - What follows the pixels of the model.
    pub fn new(pixels: Pixels, seams: Arc<Seams>) -> Self {
        let count = pixels.bytes().len() / 4;
        Self {
            before: pixels.clone(),
            pixels,
            seams,
            strongest: vec![0.0; count],
            positions: vec![0; count],
            path: BrushPath::default(),
            recent: BTreeSet::new(),
            last_tile: None,
            changed: BTreeSet::new(),
            work: 0,
            most_work: u64::MAX,
        }
    }

    /// The same stroke, whose brush stops once the canvases went through too much.
    ///
    /// # Arguments
    ///
    /// * `most_work` - The most that they may go through. See [`Canvas::touch`].
    pub fn with_most_work(mut self, most_work: u64) -> Self {
        self.most_work = most_work;
        self
    }

    /// Whether the brush stopped before its end. See [`with_most_work`](Self::with_most_work).
    pub fn is_too_long(&self) -> bool {
        self.work > self.most_work
    }

    /// Moves the brush to a place of the screen. Each canvas shows the image in its own way, such
    /// as the other side of a model that is painted along.
    ///
    /// # Arguments
    ///
    /// * `place` - On the screen.
    /// * `brush` - What the user paints with.
    /// * `canvases` - What shows the image, each one in its own way.
    pub fn go_to(&mut self, place: Vec2, brush: &Brush, canvases: &[&dyn Canvas]) {
        let step = brush.radius * 2.0 * brush.spacing;
        for mark in self.path.go_to(place, step) {
            if self.is_too_long() {
                return;
            }
            self.dab(mark.center, mark.motion, brush, canvases);
        }
    }

    /// Paints once. Every new color comes from the pixels as they are before the dab.
    ///
    /// # Arguments
    ///
    /// * `center` - On the screen.
    /// * `motion` - From the last place, on the screen.
    /// * `brush` - What the user paints with.
    /// * `canvases` - What shows the image, each one in its own way.
    fn dab(&mut self, center: Vec2, motion: Vec2, brush: &Brush, canvases: &[&dyn Canvas]) {
        let radius = brush.radius;
        let mut touched: Vec<(Touched, f32, usize)> = Vec::new();
        for (number, canvas) in canvases.iter().enumerate() {
            self.work += canvas.touch(&Dab { center, radius }, &mut |it| {
                let falloff = (brush.falloff)(it.distance).clamp(0.0, 1.0);
                let amount = brush.strength * falloff * it.visibility;
                if !self.is_stronger(amount, it.index, brush) {
                    return;
                }
                let position = &mut self.positions[it.index as usize];
                match touched.get_mut((*position as usize).wrapping_sub(1)) {
                    Some(known) if known.1 >= amount => {}
                    Some(known) => *known = (it, amount, number),
                    None => {
                        touched.push((it, amount, number));
                        *position = touched.len() as u32;
                    }
                }
            });
        }
        for (it, ..) in &touched {
            self.positions[it.index as usize] = 0;
        }
        let colors: Vec<_> = touched
            .iter()
            .filter_map(|(it, amount, number)| {
                let sample = Sample {
                    canvas: canvases[*number],
                    pixels: &self.pixels,
                    before: &self.before,
                    pixel: self.pixels.pixel(it.index),
                    place: it.place,
                    color: brush.color,
                    motion,
                    source: brush.source,
                };
                Some((it.index, *amount, (brush.effect)(&sample)?))
            })
            .collect();
        for (index, amount, color) in colors {
            self.mix(index, amount, color, brush);
        }
    }

    /// Whether the brush is strong enough to change a pixel.
    ///
    /// # Arguments
    ///
    /// * `amount` - How much of the new color it would put, from 0 to 1.
    /// * `index` - The number of the pixel, row by row from the top.
    /// * `brush` - What the user paints with.
    fn is_stronger(&self, amount: f32, index: u32, brush: &Brush) -> bool {
        let least = match brush.builds_up {
            true => 0.0,
            false => self.strongest[index as usize],
        };
        amount > least
    }

    /// Paints everything that goes with what is at a place.
    ///
    /// # Arguments
    ///
    /// * `place` - On the screen.
    /// * `tolerance` - How far a color can be from the first one, from 0 to 1.
    /// * `brush` - What the user paints with.
    /// * `canvases` - What shows the image, each one in its own way.
    pub fn fill(&mut self, place: Vec2, tolerance: f32, brush: &Brush, canvases: &[&dyn Canvas]) {
        let starts = canvases.iter().filter_map(|it| Some((*it, it.at(place)?)));
        let areas = starts.map(|(canvas, start)| canvas.area(start, &self.before, tolerance));
        let pixels: Vec<_> = areas.flatten().collect();
        for index in pixels {
            self.mix(index, brush.strength, brush.color, brush);
        }
    }

    /// Puts a color on a pixel, and on those that follow it.
    ///
    /// # Arguments
    ///
    /// * `index` - The number of the pixel, row by row from the top.
    /// * `amount` - How much of the new color to put, from 0 to 1.
    /// * `color` - Red, green and blue.
    /// * `brush` - What the user paints with.
    fn mix(&mut self, index: u32, amount: f32, color: Vec4, brush: &Brush) {
        if !self.is_stronger(amount, index, brush) {
            return;
        }
        let under = if brush.builds_up {
            self.pixels.get(index)
        } else {
            self.strongest[index as usize] = amount;
            self.before.get(index)
        };
        let new = (brush.blend)(under, color, amount);
        self.pixels.set(index, new, brush.channels);
        let size = self.pixels.size();
        let mut mark = |index: u32| {
            let tile = [index % size.x / TILE, index / size.x / TILE];
            if self.last_tile.replace(tile) != Some(tile) {
                self.recent.insert(tile);
            }
        };
        mark(index);
        self.seams.spread(&mut self.pixels, index, mark);
    }

    /// The parts of the image that changed since the last call.
    pub fn take_changes(&mut self) -> Vec<Patch> {
        let recent = std::mem::take(&mut self.recent);
        self.last_tile = None;
        let patches = patches(&self.pixels, &recent);
        self.changed.extend(recent);
        patches
    }

    /// What the whole stroke changed.
    pub fn finish(mut self) -> Finished {
        self.changed.append(&mut self.recent);
        Finished {
            before: patches(&self.before, &self.changed),
            after: patches(&self.pixels, &self.changed),
        }
    }
}

/// Copies squares of an image.
///
/// # Arguments
///
/// * `pixels` - The colors of the image.
/// * `tiles` - The column and the row of each square.
fn patches(pixels: &Pixels, tiles: &BTreeSet<[u32; 2]>) -> Vec<Patch> {
    let size = pixels.size();
    let patches = tiles.iter().map(|tile| {
        let min = UVec2::from(*tile) * TILE;
        let area = Area {
            min: min.into(),
            size: (size - min).min(UVec2::splat(TILE)).into(),
        };
        let rows = area.rows(size.into());
        let pixels = rows.flat_map(|row| &pixels.bytes()[row]).copied().collect();
        Patch { area, pixels }
    });
    patches.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FlatCanvas;
    use std::cell::Cell;

    const CANVAS: FlatCanvas = FlatCanvas {
        size: UVec2::new(128, 8),
        origin: Vec2::ZERO,
        scale: 1.0,
    };

    fn brush() -> Brush {
        Brush {
            effect: |sample| Some(sample.color),
            blend: |under, over, amount| under.lerp(over, amount),
            falloff: |_| 1.0,
            color: Vec4::ONE,
            radius: 2.0,
            strength: 0.5,
            spacing: 0.25,
            builds_up: false,
            channels: [true; 4],
            source: None,
        }
    }

    fn stroke() -> Stroke {
        Stroke::new(Pixels::new([128, 8], vec![0; 128 * 8 * 4]), Arc::default())
    }

    #[test]
    fn a_stroke_is_even_unless_it_builds_up() {
        for builds_up in [false, true] {
            let brush = Brush {
                builds_up,
                ..brush()
            };
            let mut stroke = stroke();
            stroke.go_to(Vec2::new(10.0, 4.0), &brush, &[&CANVAS]);
            stroke.go_to(Vec2::new(30.0, 4.0), &brush, &[&CANVAS]);
            stroke.go_to(Vec2::new(10.0, 4.0), &brush, &[&CANVAS]);
            let middle = stroke.pixels.get(3 * 128 + 20).x;
            assert_eq!(middle > 0.6, builds_up, "{middle}");
        }
    }

    #[test]
    fn dabs_are_evenly_spread_whatever_the_frames() {
        let count = |stops: &[f32]| {
            let mut stroke = stroke();
            let brush = Brush {
                builds_up: true,
                strength: 0.01,
                spacing: 1.0,
                blend: |under, over, amount| under + over * amount,
                ..brush()
            };
            for x in stops {
                stroke.go_to(Vec2::new(*x, 4.0), &brush, &[&CANVAS]);
            }
            stroke.finish().after
        };
        assert_eq!(count(&[10.0, 60.0]), count(&[10.0, 11.5, 12.0, 37.0, 60.0]));
        assert_eq!(count(&[10.0, 10.5]), count(&[10.0]));
    }

    #[test]
    fn a_stroke_knows_what_it_changed() {
        let mut stroke = stroke();
        stroke.go_to(Vec2::new(10.0, 4.0), &brush(), &[&CANVAS]);
        let changes = stroke.take_changes();
        let expected = Area {
            min: [0, 0],
            size: [64, 8],
        };
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].area, expected);
        assert!(stroke.take_changes().is_empty());
        stroke.go_to(Vec2::new(90.0, 4.0), &brush(), &[&CANVAS]);
        let finished = stroke.finish();
        assert_eq!(finished.after.len(), 2);
        assert!(
            finished
                .before
                .iter()
                .all(|it| it.pixels.iter().all(|it| *it == 0))
        );
    }

    #[test]
    fn two_canvases_do_not_paint_twice() {
        let mut stroke = stroke();
        let brush = Brush {
            builds_up: true,
            ..brush()
        };
        stroke.go_to(Vec2::new(10.0, 4.0), &brush, &[&CANVAS, &CANVAS]);
        let color = stroke.pixels.get(4 * 128 + 10).x;
        assert!((color - 0.5).abs() < 0.01);
    }

    #[test]
    fn filling_stops_at_other_colors() {
        let mut stroke = stroke();
        stroke.before.set(5, Vec4::ONE, [true; 4]);
        let whole = Brush {
            strength: 1.0,
            ..brush()
        };
        stroke.fill(Vec2::new(60.0, 4.0), 0.1, &whole, &[&CANVAS]);
        assert_eq!(stroke.pixels.get(5), Vec4::ZERO);
        assert_eq!(stroke.pixels.get(6), Vec4::ONE);
    }

    /// An image that takes long to go through, and counts the dabs.
    struct Slow(Cell<u64>);

    impl Canvas for Slow {
        fn touch(&self, _: &Dab, _: &mut dyn FnMut(Touched)) -> u64 {
            self.0.set(self.0.get() + 1);
            1000
        }

        fn at(&self, _: Vec2) -> Option<Vec2> {
            None
        }

        fn area(&self, _: Vec2, _: &Pixels, _: f32) -> Vec<u32> {
            Vec::new()
        }
    }

    #[test]
    fn a_stroke_stops_when_it_takes_too_long() {
        for (most_work, dabs) in [(10_000, 11), (1_000_000, 101)] {
            let slow = Slow(Cell::default());
            let mut stroke = stroke().with_most_work(most_work);
            stroke.go_to(Vec2::ZERO, &brush(), &[&slow]);
            stroke.go_to(Vec2::X * 100.0, &brush(), &[&slow]);
            assert_eq!(slow.0.get(), dabs);
            assert_eq!(stroke.is_too_long(), dabs == 11);
        }
    }
}
