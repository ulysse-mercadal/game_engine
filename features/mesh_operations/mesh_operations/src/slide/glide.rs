//! Moves vertices, with what is drawn on the faces around them.

use edit_mesh_types::{Domain, EditMesh, Topology, Values};
use glam::{Vec2, Vec3};

/// Where a vertex goes.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    pub vertex: u32,
    /// The edge that it follows, if there is one.
    pub edge: Option<u32>,
    /// How far it goes.
    pub way: Vec3,
    /// How far it goes on the edge: 1 is its other end.
    pub part: f32,
}

/// The mesh with these vertices somewhere else. Texture coordinates follow those that go along an
/// edge, so that the texture stays in place on the surface.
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
        positions[glide.vertex as usize] += glide.way;
    }
    let maps = mesh.attributes().iter();
    let maps = maps.filter(|it| it.domain == Domain::Corner);
    for map in maps {
        let Values::Vec2(old) = &*map.values else {
            continue;
        };
        let new = glides.iter().flat_map(|it| drawn(mesh, topology, old, it));
        let new: Vec<_> = new.collect();
        let values = moved.values_mut::<Vec2>(Domain::Corner, &map.name);
        for (corner, value) in new {
            values[corner as usize] = value;
        }
    }
    moved
}

/// The texture coordinates of the corners of a vertex once it moved. Those that are apart from the
/// ones along the edge, across a seam, stay as they are.
///
/// # Arguments
///
/// * `mesh` - The mesh, before.
/// * `topology` - The topology of `mesh`.
/// * `old` - The coordinates of all the corners.
/// * `glide` - Where the vertex goes.
fn drawn(mesh: &EditMesh, topology: &Topology, old: &[Vec2], glide: &Glide) -> Vec<(u32, Vec2)> {
    let sides = glide.edge.map(|edge| topology.edge_corners(edge));
    let sides = sides.unwrap_or_default().iter().map(|start| {
        let end = topology.next(*start);
        match mesh.corner_vertex(*start) == glide.vertex {
            true => [*start, end],
            false => [end, *start],
        }
    });
    let sides: Vec<_> = sides.collect();
    let corners = topology.vertex_corners(glide.vertex).iter();
    let corners = corners.filter_map(|corner| {
        let own = old[*corner as usize];
        let here = sides.iter().filter(|[one, _]| old[*one as usize] == own);
        let is_same_face = |[one, _]: &&[u32; 2]| one == corner;
        let side = here.clone().find(is_same_face);
        let [_, other] = side.or_else(|| here.clone().next())?;
        Some((*corner, own.lerp(old[*other as usize], glide.part)))
    });
    corners.collect()
}
