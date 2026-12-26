//! Lighter versions of a mesh, for when it is small on the image.

mod choose;
mod closest;
mod collapse;

pub use choose::{Detail, Sharpness};

use collapse::Surface;
use scene_types::Mesh;
use std::ops::Range;
use std::sync::atomic::AtomicBool;

/// Meshes with fewer triangles are already light.
const FEWEST_TRIANGLES: usize = 64;
/// Each level has about this part of the triangles of the one before.
const RATIO: f64 = 0.5;
/// A level that does not remove at least this part of the triangles is not worth its memory.
const WORTH: f64 = 0.2;
/// More levels would only be for meshes that are too small to matter.
const MOST_LEVELS: usize = 12;

/// A lighter version of a mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    /// Its triangles, among all the indices.
    pub indices: Range<u32>,
    /// How far it is from the mesh, more or less. A texture or a shading that is not at the same place counts too.
    pub error: f32,
}

/// Every version of a mesh. They all use the same vertices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Levels {
    /// The triangles of all the levels, starting with those of the mesh.
    pub indices: Vec<u32>,
    /// The first one is the mesh itself. Each next one is lighter.
    pub all: Vec<Level>,
}

impl Levels {
    /// Makes lighter versions of a mesh. It is slow for a large one: about twenty seconds for a million
    /// triangles.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `is_stopped` - Once it is on, nobody wants the result, which is then not complete.
    pub fn new(mesh: &Mesh, is_stopped: &AtomicBool) -> Self {
        let mut levels = Self::default();
        levels.add(mesh.indices(), 0.0);
        if !Self::is_useful(mesh) {
            return levels;
        }
        let mut surface = Surface::new(mesh);
        let mut count = mesh.indices().len() / 3;
        while count >= FEWEST_TRIANGLES && levels.all.len() < MOST_LEVELS {
            surface.reduce((count as f64 * RATIO) as usize, is_stopped);
            if surface.count() as f64 > count as f64 * (1.0 - WORTH) {
                break;
            }
            count = surface.count();
            levels.add(&surface.indices(), surface.error());
        }
        levels
    }

    /// Whether a mesh has enough triangles for lighter versions to help.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn is_useful(mesh: &Mesh) -> bool {
        mesh.indices().len() / 3 >= FEWEST_TRIANGLES
    }

    /// Adds a level after the others.
    ///
    /// # Arguments
    ///
    /// * `indices` - Its triangles.
    /// * `error` - How far its surface is from the one of the mesh.
    fn add(&mut self, indices: &[u32], error: f32) {
        let start = self.indices.len() as u32;
        self.indices.extend(indices);
        let indices = start..self.indices.len() as u32;
        self.all.push(Level { indices, error });
    }
}
