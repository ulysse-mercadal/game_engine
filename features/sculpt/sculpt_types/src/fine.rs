use crate::SculptSurface;
use crate::nearby::nearest_in_triangle;
use crate::places::{Bounds, Zone};
use crate::surface::SculptHit;
use edit_mesh_types::{Domain, EditMesh, Mix, names};
use glam::Vec3;
use mesh_detail_types::{CornerLook, Detail, DetailSurface};
use mesh_tools_types::Ray;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

/// How small the triangles can be below a brush, as a part of its radius. Smaller ones would take all the memory.
const FINEST: f32 = 0.003;

/// A sculpture whose triangles are cut and merged below the brush. It is made for a stroke, and is a mesh again after it.
///
/// It is cut in the same pieces as the [`SculptSurface`] that it comes from, so that a brush only looks at what is close.
#[derive(Clone, Debug)]
pub struct FineSurface {
    detail: DetailSurface,
    pieces: Vec<FinePiece>,
    /// The piece of each face of the first mesh. `None` for those that are hidden.
    piece_of_face: Arc<[Option<u32>]>,
    /// The piece that has each triangle.
    homes: Vec<Option<u32>>,
    /// Whether a triangle was cut or merged.
    has_new_faces: bool,
}

/// Triangles that are close to each other.
#[derive(Clone, Debug)]
struct FinePiece {
    triangles: Vec<u32>,
    bounds: Bounds,
}

/// What a brush touches on one side of the symmetry.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FreeZone<'a> {
    /// Where the triangles get the right size.
    pub refined: Zone,
    /// Where the brush may move something.
    pub touched: Zone,
    /// How free each vertex of the first mesh is, from 0 to 1. `None` if all of them are.
    pub free: Option<&'a [f32]>,
}

/// A part of the surface as a mesh, for a brush to touch it.
pub(crate) struct Patch {
    pub surface: SculptSurface,
    /// The vertices of the whole surface.
    pub vertices: Vec<u32>,
    /// What each one is made from in the first mesh.
    pub from: Vec<Mix>,
}

impl FineSurface {
    /// The triangles of a surface.
    ///
    /// # Arguments
    ///
    /// * `surface` - The surface.
    pub fn new(surface: &SculptSurface) -> Self {
        let detail = DetailSurface::new(Arc::new(surface.mesh().clone()));
        let piece_of_face = surface.piece_of_face().clone();
        let nothing = FinePiece {
            triangles: Vec::new(),
            bounds: Bounds::around(std::iter::empty()),
        };
        let mut fine = Self {
            pieces: vec![nothing; surface.places().pieces.len()],
            homes: Vec::new(),
            has_new_faces: false,
            piece_of_face,
            detail,
        };
        let all: Vec<_> = (0..fine.detail.count() as u32).collect();
        fine.follow(&all);
        fine
    }

    /// The mesh that it is now. The faces that no brush came close to are still as they were.
    pub fn mesh(&self) -> EditMesh {
        self.detail.mesh()
    }

    /// Whether a triangle was cut or merged since the start.
    pub fn has_new_faces(&self) -> bool {
        self.has_new_faces
    }

    /// How many triangles there are.
    pub fn triangle_count(&self) -> usize {
        self.detail.triangle_count()
    }

    /// The first triangle that a ray meets, on either side. Its face is the one of the first mesh. `None` if it meets none.
    ///
    /// # Arguments
    ///
    /// * `ray` - The ray.
    /// * `distances` - The distances to look at.
    pub fn hit(&self, ray: Ray, distances: Range<f32>) -> Option<SculptHit> {
        let mut nearest: Option<(f32, u32)> = None;
        for piece in &self.pieces {
            let end = nearest.map_or(distances.end, |(distance, _)| distance);
            if !piece.bounds.is_crossed(ray, distances.start..end) {
                continue;
            }
            let hits = piece.triangles.iter().filter_map(|triangle| {
                let distance = ray.distance_to(self.detail.corners(*triangle)?)?;
                let is_in = (distances.start..end).contains(&distance);
                is_in.then_some((distance, *triangle))
            });
            nearest = hits.min_by(|a, b| a.0.total_cmp(&b.0)).or(nearest);
        }
        let (distance, triangle) = nearest?;
        Some(SculptHit {
            face: self.detail.face(triangle)?,
            place: ray.origin + ray.direction * distance,
            normal: self.detail.area_normal(triangle).normalize_or_zero(),
            distance,
        })
    }

    /// The lowest and the highest corner of a box around what is visible.
    pub fn limits(&self) -> [Vec3; 2] {
        let corners = self.pieces.iter().flat_map(|piece| piece.bounds.corners());
        Bounds::around(corners).corners()
    }

    /// Cuts and merges the triangles below a brush. Those that are hidden or that have a vertex that is fully protected
    /// stay as they are, but for the edges that they share with others. Returns the triangles that changed.
    ///
    /// # Arguments
    ///
    /// * `zones` - What the brush touches.
    /// * `radius` - The one of the brush.
    /// * `detail` - How large the triangles have to be.
    pub(crate) fn refine(&mut self, zones: &[FreeZone], radius: f32, detail: &Detail) -> Vec<u32> {
        let mask = self.detail.base().clone();
        let mask = mask.values::<f32>(Domain::Vertex, names::MASK);
        let is_free = |surface: &DetailSurface, triangle: u32, free: Option<&[f32]>| {
            let mut vertices = surface.vertices(triangle).into_iter().flatten();
            vertices.all(|vertex| {
                let from = surface.from(vertex);
                let free = free.map_or(1.0, |free| from.sum(|it| free[it]));
                free > 0.0 && mask.is_none_or(|mask| from.sum(|it| mask[it]) < 1.0)
            })
        };
        let piece_of_face = self.piece_of_face.clone();
        let is_shown = |surface: &DetailSurface, triangle: u32| {
            let face = surface.face(triangle);
            face.is_some_and(|face| piece_of_face[face as usize].is_some())
        };
        let is_in = |surface: &DetailSurface, triangle: u32| {
            let corners = surface.corners(triangle);
            let Some(corners) = corners.filter(|_| is_shown(surface, triangle)) else {
                return false;
            };
            let mut zones = zones.iter();
            zones.any(|zone| {
                is_near(&zone.refined, corners) && is_free(surface, triangle, zone.free)
            })
        };
        let refined: Vec<_> = zones.iter().map(|zone| zone.refined).collect();
        let near = self.triangles_in(&refined);
        let detail = Detail {
            longest: detail.longest.max(radius * FINEST),
            ..*detail
        };
        let mut changed = self.detail.refine(&near, &detail, is_in).triangles;
        changed.sort_unstable();
        changed.dedup();
        self.has_new_faces |= !changed.is_empty();
        self.follow(&changed);
        changed
    }

    /// The part of the surface that a brush may touch, with what is around it. `None` if nothing is there.
    ///
    /// # Arguments
    ///
    /// * `zones` - What the brush touches.
    pub(crate) fn patch(&self, zones: &[FreeZone]) -> Option<Patch> {
        let touched: Vec<_> = zones.iter().map(|zone| zone.touched).collect();
        let triangles = self.triangles_in(&touched);
        let mut known = HashMap::new();
        let mut vertices = Vec::new();
        let faces = triangles.iter().filter_map(|triangle| {
            let corners = self.detail.vertices(*triangle)?;
            let corners = corners.map(|vertex| {
                *known.entry(vertex).or_insert_with(|| {
                    vertices.push(vertex);
                    vertices.len() as u32 - 1
                })
            });
            Some(corners.to_vec())
        });
        let faces: Vec<_> = faces.collect();
        let places = vertices.iter().map(|vertex| self.detail.place(*vertex));
        let mut mesh = EditMesh::new(places.collect(), &faces, &[]).ok()?;
        let from = vertices.iter().map(|vertex| self.detail.from(*vertex));
        let from: Vec<_> = from.cloned().collect();
        let mask = self
            .detail
            .base()
            .values::<f32>(Domain::Vertex, names::MASK);
        if let Some(mask) = mask {
            let own = mesh.values_mut::<f32>(Domain::Vertex, names::MASK);
            for (own, from) in own.iter_mut().zip(&from) {
                *own = from.sum(|vertex| mask[vertex]);
            }
        }
        (!faces.is_empty()).then(|| Patch {
            surface: SculptSurface::new(&mesh),
            vertices,
            from,
        })
    }

    /// Takes what a brush did to a part of the surface. Returns the triangles that are drawn in another way.
    ///
    /// # Arguments
    ///
    /// * `patch` - The part.
    /// * `moved` - Those of its vertices that have another place, or another normal.
    pub(crate) fn take(&mut self, patch: &Patch, moved: &[u32]) -> Vec<u32> {
        let mut changed = Vec::new();
        for vertex in moved {
            let own = patch.vertices[*vertex as usize];
            self.detail.move_to(own, patch.surface.position(*vertex));
            changed.extend(self.detail.around(own));
        }
        changed.sort_unstable();
        changed.dedup();
        self.follow(&changed);
        changed
    }

    /// How many numbers of triangles there are. Some can be free.
    pub(crate) fn count(&self) -> usize {
        self.detail.count()
    }

    /// The face of the first mesh that a triangle is a part of. `None` if it is gone or hidden.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    pub(crate) fn face(&self, triangle: u32) -> Option<u32> {
        let face = self.detail.face(triangle)?;
        self.piece_of_face[face as usize].map(|_| face)
    }

    /// How the corners of a triangle are drawn, with their places. `None` if it is gone.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    pub(crate) fn look(&self, triangle: u32) -> Option<[(Vec3, CornerLook); 3]> {
        let places = self.detail.corners(triangle)?;
        let looks = self.detail.look(triangle)?;
        Some([0, 1, 2].map(|corner| (places[corner], looks[corner])))
    }

    /// How much each corner of a triangle is protected, from 0 to 1. `None` if nothing is, or if it is gone.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    pub(crate) fn mask(&self, triangle: u32) -> Option<[f32; 3]> {
        let mask = self
            .detail
            .base()
            .values::<f32>(Domain::Vertex, names::MASK)?;
        let vertices = self.detail.vertices(triangle)?;
        Some(vertices.map(|vertex| self.detail.from(vertex).sum(|it| mask[it])))
    }

    /// The first mesh.
    pub(crate) fn base(&self) -> &EditMesh {
        self.detail.base()
    }

    /// The triangles that are close enough for a brush to touch them, by number: how the pieces are cut must not change
    /// what the brush does.
    ///
    /// # Arguments
    ///
    /// * `zones` - Where the brush is.
    fn triangles_in(&self, zones: &[Zone]) -> Vec<u32> {
        let is_there = |bounds: &Bounds| zones.iter().any(|zone| zone.touches(bounds));
        let pieces = self.pieces.iter().filter(|piece| is_there(&piece.bounds));
        let triangles = pieces.flat_map(|piece| &piece.triangles).copied();
        let near = triangles.filter(|triangle| {
            let corners = self.detail.corners(*triangle);
            corners.is_some_and(|corners| zones.iter().any(|zone| is_near(zone, corners)))
        });
        let mut near: Vec<_> = near.collect();
        near.sort_unstable();
        near
    }

    /// Puts triangles that changed in the right pieces.
    ///
    /// # Arguments
    ///
    /// * `changed` - The triangles, each one once.
    fn follow(&mut self, changed: &[u32]) {
        self.homes.resize(self.detail.count(), None);
        let (mut left, mut touched) = (Vec::new(), Vec::new());
        for triangle in changed {
            let face = self.detail.face(*triangle);
            let new = face.and_then(|face| self.piece_of_face[face as usize]);
            let old = std::mem::replace(&mut self.homes[*triangle as usize], new);
            touched.extend(new);
            if old != new {
                left.extend(old);
                new.into_iter()
                    .for_each(|new| self.pieces[new as usize].triangles.push(*triangle));
            }
        }
        for index in once(left.clone()) {
            let homes = &self.homes;
            let triangles = &mut self.pieces[index as usize].triangles;
            triangles.retain(|triangle| homes[*triangle as usize] == Some(index));
        }
        touched.extend(left);
        for index in once(touched) {
            let triangles = self.pieces[index as usize].triangles.iter();
            let corners = triangles.filter_map(|triangle| self.detail.corners(*triangle));
            self.pieces[index as usize].bounds = Bounds::around(corners.flatten());
        }
    }
}

/// Whether a part of a triangle can be in a zone.
///
/// # Arguments
///
/// * `zone` - The zone.
/// * `corners` - The triangle.
fn is_near(zone: &Zone, corners: [Vec3; 3]) -> bool {
    match zone {
        Zone::Ball { center, radius } => {
            nearest_in_triangle(*center, corners).distance(*center) <= *radius
        }
        Zone::Line { .. } => zone.touches(&Bounds::around(corners.into_iter())),
    }
}

/// Leaves out what is there several times.
///
/// # Arguments
///
/// * `items` - The items.
fn once(mut items: Vec<u32>) -> Vec<u32> {
    items.sort_unstable();
    items.dedup();
    items
}
