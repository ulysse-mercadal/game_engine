use crate::SculptSurface;
use crate::surface::compute;
use edit_mesh_types::{Domain, EditMesh};
use glam::Vec3;
use scene_types::{Mesh, VertexMove};

/// A mesh that the renderer has for a part of the surface.
#[derive(Clone, Copy, Debug)]
pub struct DrawnPart<'a> {
    pub mesh: &'a Mesh,
    /// The vertex of the surface that each of its vertices comes from.
    pub vertices: &'a [u32],
    /// The face of the surface that each of its triangles comes from.
    pub faces: &'a [u32],
}

/// Finds what to change in what is drawn when the surface moves.
#[derive(Clone, Debug)]
pub struct DrawnSurface {
    /// How many meshes there are.
    parts: usize,
    /// What is drawn for each vertex, one vertex after the other.
    drawn: Vec<Drawn>,
    /// Where those of each vertex end. They start where those of the vertex before end.
    ends: Vec<u32>,
    /// The number of the smooth part of each corner, see [`smooth_parts`](edit_mesh_types::EditMesh::smooth_parts).
    smooth: Vec<u32>,
}

/// A vertex of a mesh that is drawn.
#[derive(Clone, Copy, Debug)]
struct Drawn {
    part: u32,
    index: u32,
    /// One of the corners of the surface that it is drawn for.
    corner: u32,
}

impl DrawnSurface {
    /// Links a surface to the meshes that are drawn for it. It is long for a large one.
    ///
    /// # Arguments
    ///
    /// * `surface` - The surface, with the same faces as when these meshes were made.
    /// * `parts` - The meshes, made with [`parts_to_move`](edit_mesh_types::EditMesh::parts_to_move).
    pub fn new(surface: &SculptSurface, parts: &[DrawnPart]) -> Self {
        let mesh = surface.mesh();
        let mut found = Vec::new();
        for (number, part) in (0..).zip(parts) {
            let drawn = drawn_corners(mesh, part);
            found.extend(drawn.into_iter().map(|(vertex, index, corner)| {
                let drawn = Drawn {
                    part: number,
                    index,
                    corner,
                };
                (vertex, drawn)
            }));
        }
        let mut ends = vec![0; mesh.count(Domain::Vertex)];
        for (vertex, _) in &found {
            ends[*vertex as usize] += 1;
        }
        let mut total = 0;
        for end in &mut ends {
            total += *end;
            *end = total;
        }
        found.sort_unstable_by_key(|(vertex, drawn)| (*vertex, drawn.part, drawn.index));
        Self {
            parts: parts.len(),
            drawn: found.into_iter().map(|(_, drawn)| drawn).collect(),
            ends,
            smooth: mesh.smooth_parts(surface.topology()),
        }
    }

    /// What to change in each mesh, in the order that they were given in.
    ///
    /// # Arguments
    ///
    /// * `surface` - The surface as it is now.
    /// * `vertices` - Those that [`move_vertices`](SculptSurface::move_vertices) gave.
    pub fn redraw(&self, surface: &SculptSurface, vertices: &[u32]) -> Vec<Vec<VertexMove>> {
        let normals = compute(vertices, |vertex| {
            let drawn = self.of(vertex).iter();
            let normals = drawn.map(|drawn| self.normal(surface, vertex, drawn.corner));
            normals.collect::<Vec<_>>()
        });
        let mut parts = vec![Vec::new(); self.parts];
        for (vertex, normals) in vertices.iter().zip(normals) {
            for (drawn, normal) in self.of(*vertex).iter().zip(normals) {
                let look = [surface.position(*vertex), normal];
                parts[drawn.part as usize].push((drawn.index, look));
            }
        }
        parts
    }

    /// What is drawn for a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    fn of(&self, vertex: u32) -> &[Drawn] {
        let vertex = vertex as usize;
        let start = vertex.checked_sub(1).map_or(0, |before| self.ends[before]);
        &self.drawn[start as usize..self.ends[vertex] as usize]
    }

    /// Where light sees that the surface looks at a corner.
    ///
    /// # Arguments
    ///
    /// * `surface` - The surface.
    /// * `vertex` - The vertex of the corner.
    /// * `corner` - The corner.
    fn normal(&self, surface: &SculptSurface, vertex: u32, corner: u32) -> Vec3 {
        let topology = surface.topology();
        let corners = topology.vertex_corners(vertex).iter().copied();
        let smooth = self.smooth[corner as usize];
        let corners = corners.filter(|other| self.smooth[*other as usize] == smooth);
        let face = topology.corner_face(corner);
        surface
            .corners_normal(corners)
            .normalize_or(surface.face_normal(face))
    }
}

/// Each vertex that a mesh draws, once: the vertex of the surface, its place in the mesh, and a corner of the
/// surface that it is drawn for.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `part` - What is drawn.
fn drawn_corners(mesh: &EditMesh, part: &DrawnPart) -> Vec<(u32, u32, u32)> {
    let mut is_known = vec![false; part.vertices.len()];
    let triangles = part.mesh.indices().as_chunks::<3>().0.iter();
    let drawn = triangles
        .zip(part.faces)
        .flat_map(|(triangle, face)| triangle.iter().map(|index| (*index, *face)));
    let new = drawn.filter(|(index, _)| !std::mem::replace(&mut is_known[*index as usize], true));
    let corners = new.filter_map(|(index, face)| {
        let vertex = part.vertices[index as usize];
        let corners = mesh.face(face);
        let mut corners = corners.indices().zip(corners.vertices());
        let (corner, _) = corners.find(|(_, it)| *it == vertex)?;
        Some((vertex, index, corner))
    });
    corners.collect()
}
