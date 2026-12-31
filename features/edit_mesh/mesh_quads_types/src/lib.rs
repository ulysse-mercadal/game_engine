//! Makes the surface of a mesh again with squares that follow its shape.

mod faces;
mod field;
mod finish;
mod lattice;
mod level;
mod lines;
mod net;
mod surface;

use edit_mesh_types::EditMesh;
use faces::Squares;
use mesh_tools_types::MeshRays;
use net::Net;
use surface::Surface;

/// What the user wants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuadSettings {
    /// About how many faces there are in the end. There can be more: each closed part has at least 24 of them, for it to keep
    /// a volume, and no face is wider than what it covers.
    pub count: usize,
    /// The edges with at least this angle between their faces stay in place, in radians, as well as those that are marked as
    /// sharp. `None` for none of them. The borders of the surface always stay.
    pub sharp: Option<f32>,
    /// Along which axes the mesh is one half of a larger one, that stops at 0. Its borders make a corner where they leave the
    /// middle, however straight they are, for both halves to meet there.
    pub mirror: [bool; 3],
    /// Another number gives other squares.
    pub seed: u32,
}

/// Why a mesh cannot be made again, for the user.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct QuadError(&'static str);

impl QuadError {
    /// An error for the user.
    ///
    /// # Arguments
    ///
    /// * `message` - What went wrong, in English and without a capital. The editor translates it.
    pub(crate) fn new(message: &'static str) -> Self {
        Self(message)
    }
}

/// Makes the surface of a mesh again. All its faces have four sides, about as long everywhere. It keeps its holes and its
/// parts. The new vertices and faces have the values of the closest old ones, but the new edges and corners have none:
/// there are no texture coordinates.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `settings` - What the user wants.
///
/// # Errors
///
/// If the mesh has no surface, if one of its edges has more than two faces, or if there would be too many faces.
pub fn squared(mesh: &EditMesh, settings: &QuadSettings) -> Result<EditMesh, QuadError> {
    /// Far from a quarter of a turn, for each number to give another angle.
    const TURN: f32 = 0.61803;
    let turn = settings.seed as f32 * TURN;
    let mut squares = Squares::default();
    for surface in Surface::parts(mesh, settings)? {
        squares.extend(cover(surface, turn));
    }
    Ok(squares.mesh(&mesh.with_vertex_colors(), &MeshRays::whole(mesh)))
}

/// The squares that cover a part of a surface.
///
/// # Arguments
///
/// * `surface` - The part.
/// * `turn` - How far the squares are turned at first, in radians.
fn cover(surface: Surface, turn: f32) -> Squares {
    let seats: Vec<_> = surface.nodes.iter().map(|node| node.place).collect();
    let frames = field::frames(surface.nodes, surface.links, surface.size, turn);
    let lines = &surface.lines;
    let mut net = Net::new(frames, &seats, lines, &surface.triangles, surface.size);
    net.grow();
    let mut squares = Squares::new(&net);
    squares.put_on(&MeshRays::whole(&surface.shape), lines);
    squares
}
