//! Finds which lights reach each part of what the eye sees.

use crate::shadows::Eye;
use glam::{Vec2, Vec3};
use light_render_types::{GRID, GridUniform};
use render_api::Lens;
use scene_render_types::Sphere;
use std::ops::Range;

/// Lights closer than that are all in the first slice. It is also the closest that an eye sees.
const NEAREST: f32 = 0.1;

/// The space in front of an eye, cut in cells. There are as many columns, rows and slices as [`GRID`] says.
///
/// In perspective, slices are thicker further away, as pixels are.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    position: Vec3,
    /// Towards the right of the image, its top and its middle.
    axes: [Vec3; 3],
    /// From the middle of what is seen to its sides, at a distance of 1 in perspective.
    half: Vec2,
    is_perspective: bool,
    /// The distances where the first slice starts, and where the last one ends.
    ends: [f32; 2],
}

/// The lights of each cell.
#[derive(Debug, Default, PartialEq)]
pub struct Cells {
    /// Where the lights of each cell start and stop in `lights`. The cells of a row follow each other, then the
    /// rows, then the slices.
    pub ends: Vec<[u32; 2]>,
    pub lights: Vec<u32>,
}

impl Grid {
    /// A grid that goes as far as the lights.
    ///
    /// # Arguments
    ///
    /// * `eye` - What the camera sees.
    /// * `reaches` - What each light reaches.
    pub fn new(eye: Eye, reaches: &[Sphere]) -> Self {
        let place = eye.viewpoint.place;
        let axis = |axis: Vec3| place.transform_vector3(axis).normalize_or(axis);
        let (is_perspective, height) = match eye.viewpoint.lens {
            Lens::Perspective { field_of_view } => (true, (field_of_view / 2.0).tan()),
            Lens::Orthographic { height, .. } => (false, height / 2.0),
        };
        let mut grid = Self {
            position: place.translation.into(),
            axes: [axis(Vec3::X), axis(Vec3::Y), axis(Vec3::NEG_Z)],
            half: Vec2::new(height * eye.ratio, height),
            is_perspective,
            ends: [f32::INFINITY, f32::NEG_INFINITY],
        };
        for reach in reaches {
            let [start, end] = grid.depths(*reach);
            grid.ends = [grid.ends[0].min(start), grid.ends[1].max(end)];
        }
        let nearest = if is_perspective {
            NEAREST
        } else {
            f32::NEG_INFINITY
        };
        let start = grid.ends[0].max(nearest);
        grid.ends = match start.is_finite() && grid.ends[1].is_finite() {
            true => [start, grid.ends[1].max(start * 1.01).max(start + 0.01)],
            false => [1.0, 2.0],
        };
        grid
    }

    /// What the shaders need to find the cell of a point.
    ///
    /// # Arguments
    ///
    /// * `suns` - How many lights reach everything. They are before the others.
    pub fn uniform(&self, suns: usize) -> GridUniform {
        let [start, end] = self.ends.map(|depth| self.scaled(depth));
        GridUniform {
            start,
            scale: GRID[2] as f32 / (end - start),
            suns: suns as u32,
            padding: 0,
        }
    }

    /// Finds the lights of each cell. A light can be in a few cells that it does not reach, but is in all those that
    /// it does.
    ///
    /// # Arguments
    ///
    /// * `reaches` - What each light reaches.
    /// * `first` - The number of the first of these lights.
    pub fn cells(&self, reaches: &[Sphere], first: u32) -> Cells {
        let [columns, rows, slices] = GRID.map(|count| count as usize);
        let mut ends = vec![[0; 2]; columns * rows * slices];
        let mut runs = Vec::new();
        for (light, reach) in (first..).zip(reaches) {
            self.visit(*reach, |run| runs.push((light, run)));
        }
        for (_, run) in &runs {
            ends[run.clone()].iter_mut().for_each(|cell| cell[1] += 1);
        }
        let mut count = 0;
        for cell in &mut ends {
            let start = count;
            count += cell[1];
            *cell = [start; 2];
        }
        let mut lights = vec![0; count as usize];
        for (light, run) in runs {
            for cell in &mut ends[run] {
                lights[cell[1] as usize] = light;
                cell[1] += 1;
            }
        }
        Cells { ends, lights }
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
        if !(end > self.ends[0] && start < self.ends[1]) {
            return;
        }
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
            true => depths.map(|depth| depth.max(NEAREST * 1e-3) * half),
            false => [half; 2],
        };
        let low = (places[0] / sizes[0]).min(places[0] / sizes[1]);
        let high = (places[1] / sizes[0]).max(places[1] / sizes[1]);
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
    use glam::{Affine3A, Quat};
    use render_api::Viewpoint;

    /// An eye that is not at the origin, and looks somewhere.
    ///
    /// # Arguments
    ///
    /// * `lens` - How it sees.
    fn eye(lens: Lens) -> Eye {
        let turn = Quat::from_euler(glam::EulerRot::YXZ, 0.7, -0.4, 0.2);
        Eye {
            viewpoint: Viewpoint {
                place: Affine3A::from_rotation_translation(turn, Vec3::new(3.0, 2.0, 1.0)),
                lens,
                near: 0.1,
            },
            ratio: 1.6,
        }
    }

    /// Numbers that look random, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `index` - Another number for each index.
    fn random(index: u32) -> Vec3 {
        let steps = [0.819_172_5, 0.671_043_6, 0.549_700_5];
        let place = steps.map(|step: f64| (0.5 + f64::from(index) * step).fract() as f32);
        place.into()
    }

    /// The cell of a point, found as the shader does. `None` if there is nothing to find.
    ///
    /// # Arguments
    ///
    /// * `grid` - The grid.
    /// * `eye` - What the grid was made for.
    /// * `point` - The point, in the world.
    fn cell(grid: &Grid, eye: Eye, point: Vec3) -> Option<usize> {
        let clip = eye.viewpoint.projection(eye.ratio) * point.extend(1.0);
        let place = Vec2::new(clip.x, clip.y) / clip.w;
        let depth = eye.viewpoint.forward().dot(point - grid.position);
        if place.abs().max_element() > 1.0 || clip.w <= 0.0 || depth < 0.1 {
            return None;
        }
        let uniform = grid.uniform(0);
        let scaled = if grid.is_perspective {
            depth.ln()
        } else {
            depth
        };
        let slice = ((scaled - uniform.start) * uniform.scale).max(0.0) as u32;
        let across = (place * 0.5 + 0.5) * Vec2::new(GRID[0] as f32, GRID[1] as f32);
        let column = (across.x as u32).min(GRID[0] - 1);
        let row = (across.y as u32).min(GRID[1] - 1);
        (slice < GRID[2]).then(|| ((slice * GRID[1] + row) * GRID[0] + column) as usize)
    }

    #[test]
    fn a_point_finds_every_light_that_reaches_it() {
        let lenses = [
            Lens::Perspective { field_of_view: 1.2 },
            Lens::Orthographic {
                height: 30.0,
                far: 100.0,
            },
        ];
        for eye in lenses.map(eye) {
            let lights = (0..200).map(|index| Sphere {
                center: (random(index) - 0.5) * 60.0,
                radius: 0.2 + 12.0 * random(index + 1000).x.powi(3),
            });
            let lights: Vec<_> = lights.collect();
            let grid = Grid::new(eye, &lights);
            let cells = grid.cells(&lights, 5);
            let (mut looked, mut listed, mut reached) = (0, 0, 0);
            for index in 0..20_000 {
                let point = (random(index * 7 + 3) - 0.5) * 60.0;
                let around = |light: &Sphere| light.center.distance(point) < light.radius * 0.9999;
                let found = cell(&grid, eye, point).map(|cell| cells.ends[cell]);
                let Some([start, end]) = found else {
                    continue;
                };
                let found = &cells.lights[start as usize..end as usize];
                looked += 1;
                listed += found.len();
                for (number, _) in (5..).zip(&lights).filter(|(_, light)| around(light)) {
                    assert!(found.contains(&number), "{point} {number}");
                    reached += 1;
                }
            }
            assert!(looked > 1000 && reached > 100, "{looked} {reached}");
            assert!(listed < looked * 20, "{listed} for {looked}");
        }
    }

    #[test]
    fn strange_lights_do_not_break_the_grid() {
        let eye = eye(Lens::Perspective { field_of_view: 1.0 });
        let around = |radius: f32| Sphere {
            center: eye.viewpoint.place.translation.into(),
            radius,
        };
        for radius in [1e-6, 0.05, 1.0, 1e6, f32::MAX, f32::INFINITY, f32::NAN] {
            let lights = [around(radius), around(2.0)];
            let grid = Grid::new(eye, &lights);
            let cells = grid.cells(&lights, 0);
            assert_eq!(cells.ends.last().unwrap()[1] as usize, cells.lights.len());
            let uniform = grid.uniform(2);
            assert!(uniform.start.is_finite() && uniform.scale.is_finite());
        }
        let nothing = Grid::new(eye, &[]).cells(&[], 0);
        assert!(nothing.lights.is_empty() && nothing.ends.len() == 16 * 9 * 24);
    }
}
