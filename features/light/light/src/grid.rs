//! Finds which lights reach each part of what the eye sees.

use crate::shadows::Eye;
use glam::{Vec2, Vec3};
use light_render_types::{GRID, GridUniform};
use render_api::Lens;
use scene_render_types::Sphere;
use std::ops::Range;

/// In perspective, everything closer than that is in the first slice.
const NEAREST: f32 = 0.1;
/// Nothing is drawn closer than that in perspective.
const CLOSEST: f32 = 1e-4;
/// A light that goes further than that from the eye reaches everything.
const FURTHEST: f32 = 1e9;

/// The space in front of an eye, cut in cells. There are as many columns, rows and slices as [`GRID`] says.
///
/// In perspective, slices are thicker further away, as pixels are.
#[derive(Clone, Copy, Debug)]
struct Grid {
    position: Vec3,
    /// Towards the right of the image, its top and its middle.
    axes: [Vec3; 3],
    /// From the middle of what is seen to its sides, at a distance of 1 in perspective.
    half: Vec2,
    is_perspective: bool,
    /// The distances where the first slice starts, and where the last one ends.
    ends: [f32; 2],
}

/// Which lights to look at for each point.
#[derive(Clone, Debug)]
pub struct Shares {
    /// For each light, whether to look at it everywhere. The others are in the cells.
    pub is_everywhere: Vec<bool>,
    /// How to find the cell of a point.
    pub grid: GridUniform,
    /// Where the lights of each cell start and stop, then the lights of all the cells. The cells of a row follow
    /// each other, then the rows, then the slices.
    pub cells: Vec<u32>,
}

/// Finds which lights reach each cell. A light can be in a few cells that it does not reach, but is in all those that
/// it does. One that is in most of the cells is looked at everywhere instead.
///
/// # Arguments
///
/// * `eye` - What the camera sees.
/// * `reaches` - What each light reaches.
/// * `suns` - How many lights are looked at everywhere, before these.
pub fn share_out(eye: Eye, reaches: &[Sphere], suns: usize) -> Shares {
    let grid = Grid::new(eye);
    let (near, _): (Vec<_>, Vec<_>) = reaches.iter().partition(|it| grid.is_near(**it));
    let first_try = grid.around(&near);
    let is_everywhere = reaches.iter().map(|reach| {
        let mut count = 0;
        if grid.is_near(*reach) {
            first_try.visit(*reach, |run| count += run.len());
        }
        !grid.is_near(*reach) || count > cell_count() / 2
    });
    let is_everywhere: Vec<_> = is_everywhere.collect();
    let others = reaches.iter().zip(&is_everywhere);
    let others: Vec<_> = others.filter(|(_, it)| !**it).map(|(it, _)| *it).collect();
    let grid = grid.around(&others);
    let suns = suns + reaches.len() - others.len();
    Shares {
        is_everywhere,
        grid: grid.uniform(suns),
        cells: grid.cells(&others, suns as u32),
    }
}

/// How many cells there are.
fn cell_count() -> usize {
    GRID.iter().product::<u32>() as usize
}

impl Grid {
    /// A grid that has no depth yet.
    ///
    /// # Arguments
    ///
    /// * `eye` - What the camera sees.
    fn new(eye: Eye) -> Self {
        let to_eye = eye.viewpoint.to_eye();
        let axis = |row| to_eye.row(row).truncate();
        let (is_perspective, height) = match eye.viewpoint.lens {
            Lens::Perspective { field_of_view } => (true, (field_of_view / 2.0).tan()),
            Lens::Orthographic { height, .. } => (false, height / 2.0),
        };
        Self {
            position: eye.viewpoint.place.translation.into(),
            axes: [axis(0), axis(1), -axis(2)],
            half: Vec2::new(height * eye.ratio, height),
            is_perspective,
            ends: [1.0, 2.0],
        }
    }

    /// Whether a sphere is close enough to the eye for the numbers to be precise.
    ///
    /// # Arguments
    ///
    /// * `sphere` - In the world.
    fn is_near(&self, sphere: Sphere) -> bool {
        sphere.center.distance(self.position) + sphere.radius < FURTHEST
    }

    /// The same grid, that goes as far as some lights.
    ///
    /// # Arguments
    ///
    /// * `reaches` - What each light reaches.
    fn around(self, reaches: &[Sphere]) -> Self {
        let depths = reaches.iter().map(|reach| self.depths(*reach));
        let both = |a: [f32; 2], b: [f32; 2]| [a[0].min(b[0]), a[1].max(b[1])];
        let Some([start, end]) = depths.reduce(both) else {
            return self;
        };
        let start = if self.is_perspective {
            start.max(NEAREST)
        } else {
            start
        };
        let least = (start.abs() * 0.01).max(0.01);
        Self {
            ends: [start, end.max(start + least)],
            ..self
        }
    }

    /// What the shaders need to find the cell of a point.
    ///
    /// # Arguments
    ///
    /// * `suns` - How many lights are looked at everywhere. They are before the others.
    fn uniform(&self, suns: usize) -> GridUniform {
        let [start, end] = self.ends.map(|depth| self.scaled(depth));
        GridUniform {
            start,
            scale: GRID[2] as f32 / (end - start),
            suns: suns as u32,
            padding: 0,
        }
    }

    /// The lights of each cell, as [`Shares`] has them.
    ///
    /// # Arguments
    ///
    /// * `reaches` - What each light reaches.
    /// * `first` - The number of the first of these lights.
    fn cells(&self, reaches: &[Sphere], first: u32) -> Vec<u32> {
        let mut runs = Vec::new();
        for (light, reach) in (first..).zip(reaches) {
            self.visit(*reach, |run| runs.push((light, run)));
        }
        let mut ends = vec![[0; 2]; cell_count()];
        for (_, run) in &runs {
            ends[run.clone()].iter_mut().for_each(|cell| cell[1] += 1);
        }
        let mut count = 0;
        for cell in &mut ends {
            let start = count;
            count += cell[1];
            *cell = [start; 2];
        }
        let mut numbers = vec![0; ends.len() * 2 + count as usize];
        let (places, lights) = numbers.split_at_mut(ends.len() * 2);
        for (light, run) in runs {
            for cell in &mut ends[run] {
                lights[cell[1] as usize] = light;
                cell[1] += 1;
            }
        }
        places.copy_from_slice(ends.as_flattened());
        numbers
    }

    /// Gives the cells that a sphere touches, as parts of rows.
    ///
    /// # Arguments
    ///
    /// * `sphere` - In the world.
    /// * `see` - Gets each part.
    fn visit(&self, sphere: Sphere, mut see: impl FnMut(Range<usize>)) {
        let [columns, rows, _] = GRID.map(|count| count as usize);
        let [start, end] = self.depths(sphere);
        let offset = sphere.center - self.position;
        let [x, y, middle] = self.axes.map(|axis| axis.dot(offset));
        for slice in self.slice(start)..=self.slice(end) {
            let depths = [self.depth(slice).max(start), self.depth(slice + 1).min(end)];
            let away = middle.clamp(depths[0], depths[1].max(depths[0])) - middle;
            let radius = (sphere.radius * sphere.radius - away * away)
                .max(0.0)
                .sqrt();
            let x = self.on_image([x - radius, x + radius], depths, self.half.x, columns);
            let y = self.on_image([y - radius, y + radius], depths, self.half.y, rows);
            for row in y {
                let first = (slice * rows + row) * columns;
                see(first + x.start..first + x.end);
            }
        }
    }

    /// The columns or the rows between two places.
    ///
    /// # Arguments
    ///
    /// * `places` - The lowest one and the highest one, in meters from the middle of the image.
    /// * `depths` - The closest and the furthest distances where they are.
    /// * `half` - See [`Grid::half`].
    /// * `count` - How many columns or rows there are.
    fn on_image(
        &self,
        places: [f32; 2],
        depths: [f32; 2],
        half: f32,
        count: usize,
    ) -> Range<usize> {
        let sizes = match self.is_perspective {
            true => depths.map(|depth| depth.max(CLOSEST) * half),
            false => [half; 2],
        };
        let [a, b] = sizes.map(|size| places.map(|place| place / size));
        let low = a[0].min(a[1]).min(b[0]).min(b[1]);
        let high = a[0].max(a[1]).max(b[0]).max(b[1]);
        let cell = |place: f32| (place * 0.5 + 0.5) * count as f32;
        let (low, high) = (cell(low).floor(), cell(high).floor() + 1.0);
        low.clamp(0.0, count as f32) as usize..high.clamp(0.0, count as f32) as usize
    }

    /// How far in front of the eye a sphere starts and ends.
    ///
    /// # Arguments
    ///
    /// * `sphere` - In the world.
    fn depths(&self, sphere: Sphere) -> [f32; 2] {
        let middle = self.axes[2].dot(sphere.center - self.position);
        [middle - sphere.radius, middle + sphere.radius]
    }

    /// The slice at a distance, the first or the last one if it is out of the grid.
    ///
    /// # Arguments
    ///
    /// * `depth` - How far in front of the eye.
    fn slice(&self, depth: f32) -> usize {
        let [start, end] = self.ends.map(|depth| self.scaled(depth));
        let share = (self.scaled(depth.max(self.ends[0])) - start) / (end - start);
        ((share * GRID[2] as f32) as usize).min(GRID[2] as usize - 1)
    }

    /// Where a slice starts. The first one also has what is closer to the eye.
    ///
    /// # Arguments
    ///
    /// * `slice` - Its number. Their count gives where the last one ends.
    fn depth(&self, slice: usize) -> f32 {
        if slice == 0 {
            return f32::NEG_INFINITY;
        }
        let share = slice as f32 / GRID[2] as f32;
        let [start, end] = self.ends;
        match self.is_perspective {
            true => start * (end / start).powf(share),
            false => start + (end - start) * share,
        }
    }

    /// A distance as slices see it: each one is as long as the others.
    ///
    /// # Arguments
    ///
    /// * `depth` - How far in front of the eye.
    fn scaled(&self, depth: f32) -> f32 {
        if self.is_perspective {
            depth.ln()
        } else {
            depth
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Affine3A, EulerRot, Quat};
    use light_render_types::MAX_LIGHTS;
    use render_api::Viewpoint;

    const WIDE: Lens = Lens::Perspective { field_of_view: 1.2 };
    const PLAN: Lens = Lens::Orthographic {
        height: 30.0,
        far: 100.0,
    };

    /// An eye that is not at the origin, and looks somewhere.
    ///
    /// # Arguments
    ///
    /// * `lens` - How it sees.
    /// * `stretch` - What is applied to it after it turned, as a parent does.
    fn eye(lens: Lens, stretch: Vec3) -> Eye {
        let turn = Quat::from_euler(EulerRot::YXZ, 0.7, -0.4, 0.2);
        let place = Affine3A::from_scale(stretch) * Affine3A::from_quat(turn);
        Eye {
            viewpoint: Viewpoint {
                place: Affine3A::from_translation(Vec3::new(3.0, 2.0, 1.0)) * place,
                lens,
                near: 1e-4,
            },
            ratio: 1.6,
        }
    }

    /// Numbers that look random, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `index` - Another place for each index.
    fn random(index: u32) -> Vec3 {
        let steps = [0.819_172_5, 0.671_043_6, 0.549_700_5];
        let place = steps.map(|step: f64| (0.5 + f64::from(index) * step).fract() as f32);
        place.into()
    }

    /// The numbers of the lights to look at for a point, found as the shader does. `None` if the eye does not see the
    /// point.
    ///
    /// # Arguments
    ///
    /// * `shares` - The lights.
    /// * `eye` - What the grid was made for.
    /// * `point` - The point, in the world.
    fn around(shares: &Shares, eye: Eye, point: Vec3) -> Option<Vec<u32>> {
        let clip = eye.viewpoint.projection(eye.ratio) * point.extend(1.0);
        let place = Vec2::new(clip.x, clip.y) / clip.w;
        let from: Vec3 = eye.viewpoint.place.translation.into();
        let depth = eye.viewpoint.forward().dot(point - from);
        let is_perspective = matches!(eye.viewpoint.lens, Lens::Perspective { .. });
        if !(place.abs().max_element() <= 1.0 && clip.w > 0.0) || is_perspective && depth < CLOSEST
        {
            return None;
        }
        let scaled = if is_perspective { depth.ln() } else { depth };
        let slice = ((scaled - shares.grid.start) * shares.grid.scale).max(0.0) as u32;
        let mut lights: Vec<_> = (0..shares.grid.suns).collect();
        if slice < GRID[2] {
            let across = (place * 0.5 + 0.5) * Vec2::new(GRID[0] as f32, GRID[1] as f32);
            let column = (across.x as u32).min(GRID[0] - 1);
            let row = (across.y as u32).min(GRID[1] - 1);
            let cell = ((slice * GRID[1] + row) * GRID[0] + column) as usize;
            let ends = [shares.cells[2 * cell], shares.cells[2 * cell + 1]];
            let [start, end] = ends.map(|end| end as usize + 2 * cell_count());
            lights.extend(&shares.cells[start..end]);
        }
        Some(lights)
    }

    /// Looks at points around the eye, and checks that they find every light that reaches them. Gives how many points
    /// the eye sees, how many lights they look at, and how many reach them.
    ///
    /// # Arguments
    ///
    /// * `eye` - What the camera sees.
    /// * `reaches` - What each light reaches.
    /// * `size` - How far the points are.
    fn check(eye: Eye, reaches: &[Sphere], size: f32) -> [usize; 3] {
        const SUNS: usize = 3;
        let shares = share_out(eye, reaches, SUNS);
        let mut lights: Vec<_> = reaches.iter().zip(&shares.is_everywhere).collect();
        lights.sort_by_key(|(_, is_everywhere)| !**is_everywhere);
        let from: Vec3 = eye.viewpoint.place.translation.into();
        let mut counts = [0; 3];
        for index in 0..20_000 {
            let point = from + (random(index * 7 + 3) - 0.5) * size;
            let Some(found) = around(&shares, eye, point) else {
                continue;
            };
            counts[0] += 1;
            counts[1] += found.len();
            for (number, (light, _)) in (SUNS as u32..).zip(&lights) {
                if light.center.distance(point) < light.radius * 0.9999 {
                    assert!(
                        found.contains(&number),
                        "{point} {light:?} {:?}",
                        eye.viewpoint
                    );
                    counts[2] += 1;
                }
            }
        }
        counts
    }

    /// Lights of many sizes around the eye.
    ///
    /// # Arguments
    ///
    /// * `eye` - What the camera sees.
    /// * `size` - How far they are.
    fn lamps(eye: Eye, size: f32) -> Vec<Sphere> {
        let from: Vec3 = eye.viewpoint.place.translation.into();
        let lamp = |index| Sphere {
            center: from + (random(index) - 0.5) * size,
            radius: size * (0.02 + 0.15 * random(index * 3 + 1000).x.powi(2)),
        };
        (0..200).map(lamp).collect()
    }

    #[test]
    fn a_point_finds_every_light_that_reaches_it() {
        let stretches = [
            Vec3::ONE,
            Vec3::new(-1.0, 1.0, 1.0),
            Vec3::new(1.0, 1.0, 1.5),
            Vec3::splat(2.0),
        ];
        for (lens, stretch) in [WIDE, PLAN]
            .into_iter()
            .flat_map(|lens| stretches.map(|stretch| (lens, stretch)))
        {
            let eye = eye(lens, stretch);
            let [seen, looked, reached] = check(eye, &lamps(eye, 60.0), 60.0);
            assert!(seen > 1000 && reached > 1000, "{seen} {reached}");
            assert!(looked < seen * 20, "{looked} for {seen}");
        }
    }

    #[test]
    fn tiny_scenes_have_lights() {
        let eye = eye(WIDE, Vec3::ONE);
        let [seen, _, reached] = check(eye, &lamps(eye, 0.05), 0.05);
        assert!(seen > 1000 && reached > 1000, "{seen} {reached}");
    }

    #[test]
    fn a_huge_light_does_not_hide_the_others() {
        for eye in [WIDE, PLAN].map(|lens| eye(lens, Vec3::ONE)) {
            for radius in [1e5, 1e12, f32::MAX, f32::INFINITY] {
                let mut lights = lamps(eye, 60.0);
                lights[7].radius = radius;
                let [seen, looked, _] = check(eye, &lights, 60.0);
                assert!(looked < seen * 20, "{looked} for {seen}");
            }
        }
    }

    #[test]
    fn strange_eyes_have_lights() {
        let angles = [-1.0, 4.0, 60.0].map(|field_of_view| Lens::Perspective { field_of_view });
        let flipped = Lens::Orthographic {
            height: -30.0,
            far: 100.0,
        };
        for eye in angles
            .into_iter()
            .chain([flipped])
            .map(|lens| eye(lens, Vec3::ONE))
        {
            let [seen, ..] = check(eye, &lamps(eye, 60.0), 60.0);
            assert!(seen > 100, "{seen}");
        }
    }

    #[test]
    fn nothing_breaks_the_grid() {
        let numbers = [0.0, f32::NAN, f32::INFINITY, -1.0, 1e-30, 1e8];
        for number in numbers {
            let lens = Lens::Perspective {
                field_of_view: number,
            };
            for eye in [lens, WIDE, PLAN].map(|lens| eye(lens, Vec3::ONE)) {
                let light = Sphere {
                    center: eye.viewpoint.place.translation.into(),
                    radius: number,
                };
                let shares = share_out(eye, &[light], 0);
                assert!(shares.grid.start.is_finite() && shares.grid.scale.is_finite());
            }
        }
        let nothing = share_out(eye(PLAN, Vec3::ONE), &[], 2);
        assert_eq!(
            (nothing.grid.suns, nothing.cells.len()),
            (2, 2 * cell_count())
        );
    }

    #[test]
    fn lights_that_fill_the_image_are_not_in_every_cell() {
        let eye = eye(WIDE, Vec3::ONE);
        let light = Sphere {
            center: eye.viewpoint.place.translation.into(),
            radius: 50.0,
        };
        let shares = share_out(eye, &[light; MAX_LIGHTS], 0);
        assert_eq!(shares.grid.suns as usize, MAX_LIGHTS);
        assert_eq!(shares.cells.len(), 2 * cell_count());
    }
}
