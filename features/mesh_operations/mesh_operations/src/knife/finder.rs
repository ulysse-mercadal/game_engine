//! Finds the faces that are seen near a line.

use glam::{UVec2, Vec2};
use std::ops::RangeInclusive;

/// The most columns and rows.
const MOST: f32 = 256.0;

/// The faces of an image, in the cells of a grid.
pub struct Finder {
    low: Vec2,
    /// Cells for a length of 1.
    scale: Vec2,
    columns: u32,
    /// The faces that are seen in each cell, in order.
    cells: Vec<Vec<u32>>,
    /// Those that are partly behind the eye. They can be anywhere.
    others: Vec<u32>,
}

impl Finder {
    /// Sorts faces.
    ///
    /// # Arguments
    ///
    /// * `faces` - The number of each face with the box around it in the image, or `None` if a part of it is
    ///   behind the eye.
    pub fn new(faces: impl Iterator<Item = (u32, Option<[Vec2; 2]>)>) -> Self {
        let faces: Vec<_> = faces.collect();
        let boxes = faces
            .iter()
            .filter_map(|(face, area)| Some((*face, (*area)?)));
        let start = [Vec2::INFINITY, Vec2::NEG_INFINITY];
        let [low, high] = boxes.clone().fold(start, |[low, high], (_, area)| {
            [low.min(area[0]), high.max(area[1])]
        });
        let columns = (faces.len() as f32).sqrt().ceil().clamp(1.0, MOST);
        let size = (high - low).max(Vec2::splat(f32::MIN_POSITIVE));
        let mut finder = Self {
            low,
            scale: Vec2::splat(columns) / size,
            columns: columns as u32,
            cells: vec![Vec::new(); (columns * columns) as usize],
            others: Vec::new(),
        };
        finder
            .others
            .extend(faces.iter().filter(|it| it.1.is_none()).map(|it| it.0));
        for (face, area) in boxes {
            for cell in finder.cells_of(area) {
                finder.cells[cell].push(face);
            }
        }
        finder
    }

    /// The faces that can be seen on a line, in order.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the line, in the image.
    pub fn near(&self, ends: [Vec2; 2]) -> Vec<u32> {
        let [a, b] = ends;
        let cells = self.cells_of([a.min(b), a.max(b)]);
        let faces = cells.flat_map(|cell| &self.cells[cell]).chain(&self.others);
        let mut faces: Vec<_> = faces.copied().collect();
        faces.sort_unstable();
        faces.dedup();
        faces
    }

    /// The cells that a box touches.
    ///
    /// # Arguments
    ///
    /// * `area` - Its lowest and highest corners.
    fn cells_of(&self, area: [Vec2; 2]) -> impl Iterator<Item = usize> + use<> {
        let last = Vec2::splat(self.columns as f32 - 1.0);
        let cell = |place: Vec2| -> UVec2 {
            ((place - self.low) * self.scale)
                .max(Vec2::ZERO)
                .min(last)
                .as_uvec2()
        };
        let [low, high] = area.map(cell);
        let columns = self.columns;
        let across: RangeInclusive<u32> = low.x..=high.x;
        (low.y..=high.y).flat_map(move |row| {
            across
                .clone()
                .map(move |column| (row * columns + column) as usize)
        })
    }
}
