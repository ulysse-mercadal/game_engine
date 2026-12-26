//! Moves vertices, with what is drawn on the faces around them.

use super::rails::Rail;
use crate::into_face::IntoFace;
use edit_mesh_types::{Domain, EditMesh, Topology, Values};
use glam::Vec2;

/// Where a vertex goes.
#[derive(Clone, Debug)]
pub struct Glide {
    pub vertex: u32,
    pub rail: Rail,
    /// How far it goes on the rail: 1 is its end.
    pub part: f32,
}

/// The mesh with these vertices somewhere else. Texture coordinates follow, so that the texture stays in place on the surface.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `glides` - Where the vertices go, each one at most once.
pub fn glided(mesh: &EditMesh, topology: &Topology, glides: &[Glide]) -> EditMesh {
    let mut moved = mesh.clone();
    let positions = moved.positions_mut();
    for glide in glides {
        positions[glide.vertex as usize] += glide.rail.way * glide.part;
    }
    let maps = mesh.attributes().iter();
    let maps = maps.filter(|it| it.domain == Domain::Corner);
    for map in maps {
        let Values::Vec2(old) = &*map.values else {
            continue;
        };
        let new = glides.iter().flat_map(|it| drawn(topology, old, it));
        let new: Vec<_> = new.collect();
        let values = moved.values_mut::<Vec2>(Domain::Corner, &map.name);
        for (corner, value) in new {
            values[corner as usize] = value;
        }
    }
    moved
}

/// The texture coordinates of the corners of a vertex once it moved. Those that are apart from the
/// ones along the rail, across a seam, stay as they are.
///
/// # Arguments
///
/// * `topology` - The topology of the mesh.
/// * `old` - The coordinates of all the corners.
/// * `glide` - Where the vertex goes.
fn drawn(topology: &Topology, old: &[Vec2], glide: &Glide) -> Vec<(u32, Vec2)> {
    let parts = &glide.rail.parts;
    let end = |corner: u32, part: &[IntoFace]| -> Option<Vec2> {
        let own = old[corner as usize];
        let is_same = |it: &&IntoFace| old[it.corner as usize] == own;
        let mut here = part.iter().filter(is_same);
        let same_face = here.clone().find(|it| it.corner == corner);
        let way = same_face.or_else(|| here.next())?;
        Some(
            way.end
                .iter()
                .map(|(it, much)| old[*it as usize] * *much)
                .sum(),
        )
    };
    let corners = topology.vertex_corners(glide.vertex).iter();
    let corners = corners.filter(|_| !parts.is_empty()).filter_map(|corner| {
        let ends = parts.iter().map(|part| end(*corner, part));
        let ends: Vec<_> = ends.collect::<Option<_>>()?;
        let end = ends.iter().sum::<Vec2>() / ends.len() as f32;
        Some((*corner, old[*corner as usize].lerp(end, glide.part)))
    });
    corners.collect()
}
