use crate::level::{Hold, Links, Node};
use crate::lines::{Lines, worth_following};
use crate::net::in_order;
use crate::{QuadError, QuadSettings};
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::Vec3;
use mesh_detail_types::{Detail, DetailSurface, MOST_TRIANGLES};
use mesh_tools_types::{angle_between, parts, split};
use std::collections::HashSet;
use std::sync::Arc;

/// The longest edge of the surface, as a part of the side of a square.
const FINE: f32 = 0.5;

/// About how many triangles there are in a square with edges as short as [`FINE`].
const TRIANGLES: f32 = 32.0;

/// How many squares each face of the net makes in the end.
const CUT: f32 = 4.0;

/// The fewest faces of the net around a part that is closed.
const FEWEST: f32 = 6.0;

/// Short lines are left out if there are more corners than this for each face of the net.
const CORNERS: f32 = 2.0;

/// How many sides of a square can be on the lines that stay.
const MOST_SIDES: f32 = 4.0;

/// A part of the surface to cover, made of small triangles.
pub struct Surface {
    pub nodes: Vec<Node>,
    pub links: Vec<Links>,
    pub triangles: Vec<[u32; 3]>,
    pub lines: Lines,
    /// The side of a square.
    pub size: f32,
    /// The same shape, with the faces that the user made.
    pub shape: EditMesh,
}

impl Surface {
    /// The parts of a mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `settings` - What the user wants.
    ///
    /// # Errors
    ///
    /// If the mesh has no surface, if one of its edges has faces that do not go on from each other, or if there would be too
    /// many squares.
    pub fn parts(mesh: &EditMesh, settings: &QuadSettings) -> Result<Vec<Self>, QuadError> {
        let shape = bare(mesh)?;
        let area = area_of(&shape).0;
        let count = settings.count.max(1) as f32 / CUT;
        if !area.is_finite() || area <= 0.0 {
            return Err(QuadError::new("the mesh has no surface"));
        }
        if count * TRIANGLES > MOST_TRIANGLES as f32 {
            return Err(QuadError::new("there are too many faces"));
        }
        let shape = settings.sharp.map_or_else(
            || shape.clone(),
            |angle| with_sharp_edges(&shape, mesh, angle),
        );
        let square = area / count;
        let all = split(&shape, &parts(&shape));
        let counts = all.iter().filter_map(|part| Some(size_of(part, square)?.0));
        if counts.sum::<f32>() * TRIANGLES > MOST_TRIANGLES as f32 {
            return Err(QuadError::new("there are too many faces"));
        }
        let all = all.into_iter();
        let all = all.map(|part| Self::new(part, square, settings.mirror));
        all.filter_map(Result::transpose).collect()
    }

    /// One of them. `None` if it has no area. A small part that is closed gets smaller squares, to keep a volume.
    ///
    /// # Arguments
    ///
    /// * `shape` - The part. Its sharp edges stay.
    /// * `square` - The area of a square.
    /// * `mirror` - See [`QuadSettings::mirror`].
    ///
    /// # Errors
    ///
    /// If one of its edges has more than two faces once they are cut.
    fn new(mut shape: EditMesh, square: f32, mirror: [bool; 3]) -> Result<Option<Self>, QuadError> {
        let Some((count, size)) = size_of(&shape, square) else {
            return Ok(None);
        };
        if let Some(is_sharp) = shape.values::<bool>(Domain::Edge, names::SHARP) {
            let sharp = shape.edges().iter().zip(is_sharp);
            let sharp = sharp.filter(|(_, is_sharp)| **is_sharp);
            let sharp = sharp.map(|(ends, _)| *ends).collect();
            let kept = worth_following(&shape, sharp, size, (count * CORNERS) as usize);
            let kept: HashSet<_> = kept.into_iter().collect();
            let edges: Vec<_> = shape
                .edges()
                .iter()
                .map(|ends| kept.contains(ends))
                .collect();
            shape
                .values_mut(Domain::Edge, names::SHARP)
                .copy_from_slice(&edges);
        }
        let sides = Sides::new(&shape);
        let size = size.max(sides.length / (MOST_SIDES * count));
        let mut fine = DetailSurface::new(Arc::new(shape.clone()));
        for vertex in sides.corners(&shape, mirror) {
            fine.hold_vertex(vertex);
        }
        let detail = Detail {
            longest: size * FINE,
            cuts: true,
            merges: true,
        };
        fine.refine_all(&detail, |_, _| true);
        Self::of(&fine, size, shape).map(Some)
    }

    /// The one with triangles that already have the right size.
    ///
    /// # Arguments
    ///
    /// * `fine` - The triangles.
    /// * `size` - The side of a square.
    /// * `shape` - The part that they come from.
    ///
    /// # Errors
    ///
    /// If an edge has more than two triangles.
    fn of(fine: &DetailSurface, size: f32, shape: EditMesh) -> Result<Self, QuadError> {
        let used = (0..fine.vertex_count() as u32).filter(|it| !fine.around(*it).is_empty());
        let used: Vec<_> = used.collect();
        let mut numbers = vec![0; fine.vertex_count()];
        for (number, vertex) in (0..).zip(&used) {
            numbers[*vertex as usize] = number;
        }
        let number = |vertex: u32| numbers[vertex as usize];
        let mut edges = Vec::new();
        let mut links = Vec::new();
        for vertex in &used {
            let near = fine.neighbors(*vertex);
            for ends in near.iter().map(|other| [*vertex, *other]) {
                if ends[0] < ends[1] && fine.is_kept(ends) {
                    edges.push(ends.map(number));
                }
            }
            links.push(near.into_iter().map(|other| (number(other), 1.0)).collect());
        }
        let places: Vec<_> = used.iter().map(|vertex| fine.place(*vertex)).collect();
        let lines = Lines::new(&edges, &places, |vertex| {
            fine.is_held(used[vertex as usize])
        });
        let nodes = used.iter().zip(&lines.holds);
        let triangles = (0..fine.count() as u32).filter_map(|triangle| fine.vertices(triangle));
        let triangles: Vec<_> = triangles.map(|all| all.map(number)).collect();
        if !is_surface(triangles.iter()) {
            return Err(not_a_surface());
        }
        Ok(Self {
            nodes: nodes
                .map(|(vertex, hold)| node(fine, *vertex, *hold))
                .collect(),
            links,
            triangles,
            lines,
            size,
            shape,
        })
    }
}

/// The edges of a part that the squares cannot cross.
struct Sides {
    /// The ends of those at the border.
    borders: Vec<[u32; 2]>,
    /// How long they all are. The sharp ones count twice, once for each of their faces.
    length: f32,
}

impl Sides {
    /// Those of a part.
    ///
    /// # Arguments
    ///
    /// * `shape` - The part. Its sharp edges stay.
    fn new(shape: &EditMesh) -> Self {
        let topology = Topology::new(shape);
        let mut sides = Self {
            borders: Vec::new(),
            length: 0.0,
        };
        for (edge, ends) in (0..).zip(shape.edges()) {
            let [from, to] = ends.map(|end| shape.position(end));
            let is_border = topology.edge_faces(edge).count() == 1;
            if is_border {
                sides.borders.push(*ends);
                sides.length += from.distance(to);
            } else if shape.value(Domain::Edge, names::SHARP, edge) {
                sides.length += 2.0 * from.distance(to);
            }
        }
        sides
    }

    /// The vertices where the border leaves the middle of a mirror.
    ///
    /// # Arguments
    ///
    /// * `shape` - The part.
    /// * `mirror` - See [`QuadSettings::mirror`].
    fn corners(&self, shape: &EditMesh, mirror: [bool; 3]) -> Vec<u32> {
        let axes = (0..3).filter(|axis| mirror[*axis]);
        let corners = axes.flat_map(|axis| {
            let is_on = move |vertex: u32| shape.position(vertex)[axis] == 0.0;
            self.borders
                .iter()
                .filter_map(move |[one, other]| match [is_on(*one), is_on(*other)] {
                    [true, false] => Some(*one),
                    [false, true] => Some(*other),
                    _ => None,
                })
        });
        corners.collect()
    }
}

/// What the user reads if an edge has too many faces, or faces that do not go on from each other.
fn not_a_surface() -> QuadError {
    QuadError::new(
        "an edge has more than two faces, or two that do not look the same way: make the mesh again with voxels first",
    )
}

/// The area of a mesh, and how open it is: 0 for a closed one, 1 for a flat one.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn area_of(mesh: &EditMesh) -> (f32, f32) {
    let faces = 0..mesh.count(Domain::Face) as u32;
    let normals = faces.map(|face| mesh.face_area_normal(face));
    let (sum, total) = normals.fold((Vec3::ZERO, 0.0), |(sum, total), normal| {
        (sum + normal, total + normal.length())
    });
    (total / 2.0, sum.length() / total)
}

/// How many faces the net of a part has, and the side of a square. `None` if the part has no area.
///
/// # Arguments
///
/// * `part` - The part.
/// * `square` - The area of a square, if the part is not too small for it.
fn size_of(part: &EditMesh, square: f32) -> Option<(f32, f32)> {
    let (area, openness) = area_of(part);
    if area <= 0.0 {
        return None;
    }
    let count = (area / square).max(FEWEST + (1.0 - FEWEST) * openness);
    Some((count, (area / count).sqrt()))
}

/// A vertex of the surface.
///
/// # Arguments
///
/// * `fine` - The surface.
/// * `vertex` - The vertex.
/// * `hold` - What keeps the squares there.
fn node(fine: &DetailSurface, vertex: u32, hold: Hold) -> Node {
    let around = fine.around(vertex).iter();
    let normals: Vec<_> = around.map(|triangle| fine.area_normal(*triangle)).collect();
    let mean: Vec3 = normals
        .iter()
        .map(|normal| normal.normalize_or_zero())
        .sum();
    let area = normals.iter().map(|normal| normal.length()).sum::<f32>() / 6.0;
    Node {
        place: fine.place(vertex),
        normal: mean.normalize_or(Vec3::Y),
        area: area.max(f32::MIN_POSITIVE),
        hold,
    }
}

/// The shape of a mesh and nothing else.
///
/// # Arguments
///
/// * `mesh` - The mesh.
///
/// # Errors
///
/// If an edge has more than two faces, or two that do not turn the same way.
fn bare(mesh: &EditMesh) -> Result<EditMesh, QuadError> {
    let faces: Vec<Vec<_>> = mesh.faces().map(|face| face.vertices().collect()).collect();
    if !is_surface(faces.iter()) {
        return Err(not_a_surface());
    }
    let bare = EditMesh::new(mesh.positions().to_vec(), &faces, &[]);
    bare.map_err(|_| QuadError::new("there are too many faces"))
}

/// The shape of a mesh where the edges that have to stay are marked as sharp.
///
/// # Arguments
///
/// * `bare` - The shape.
/// * `mesh` - The mesh, with the marks of the user.
/// * `sharp` - The smallest angle of the edges that stay, in radians.
fn with_sharp_edges(bare: &EditMesh, mesh: &EditMesh, sharp: f32) -> EditMesh {
    let topology = Topology::new(bare);
    let marked = mesh.edges().iter().enumerate();
    let marked = marked.filter(|(edge, _)| mesh.value(Domain::Edge, names::SHARP, *edge as u32));
    let marked: HashSet<_> = marked.map(|(_, ends)| in_order(*ends)).collect();
    let edges = (0..).zip(bare.edges()).map(|(edge, ends)| {
        let mut normals = topology
            .edge_faces(edge)
            .map(|face| bare.face_area_normal(face));
        let sides = normals.next().zip(normals.next());
        let angle = sides.map_or(0.0, |(one, other)| angle_between(one, other));
        angle >= sharp || marked.contains(&in_order(*ends))
    });
    let edges: Vec<bool> = edges.collect();
    let mut whole = bare.clone();
    whole
        .values_mut(Domain::Edge, names::SHARP)
        .copy_from_slice(&edges);
    whole
}

/// Whether each edge between faces has at most two of them, that go through it in opposite ways.
///
/// # Arguments
///
/// * `faces` - The vertices of each face.
fn is_surface(faces: impl Iterator<Item = impl AsRef<[u32]>>) -> bool {
    let mut used = HashSet::new();
    let mut sides = faces.flat_map(|face| {
        let vertices = face.as_ref().to_vec();
        let count = vertices.len();
        (0..count).map(move |at| [vertices[at], vertices[(at + 1) % count]])
    });
    sides.all(|side| used.insert(side))
}
