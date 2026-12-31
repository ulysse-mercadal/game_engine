use crate::Match;
use edit_mesh_types::{Domain, EditMesh, Mix};
use glam::Vec3;
use mesh_tools_types::{MeshRays, Nearest, SurfacePoint, in_parallel};
use modeling_types::ModifierError;

/// Longer than any mesh, but not too long to be multiplied by itself.
const FAR: f32 = 1e18;
/// How far to go to the middle of a face from its corners, to know which face is the closest one.
const TO_MIDDLE: f32 = 1e-2;

/// What finds the elements of a mesh in another one.
pub struct Links<'a> {
    mesh: &'a EditMesh,
    other: &'a EditMesh,
    matches: Match,
    farthest: f32,
    is_turned: bool,
    surface: MeshRays,
}

impl<'a> Links<'a> {
    /// Gets ready to look for elements.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh that has the elements.
    /// * `other` - The one to look in, at the right place.
    /// * `matches` - How to find an element.
    /// * `farthest` - How far to look.
    /// * `is_turned` - Whether the corners of each face of `other` are in the opposite order, because a mirror
    ///   placed it.
    pub fn new(
        mesh: &'a EditMesh,
        other: &'a EditMesh,
        matches: Match,
        farthest: Option<f32>,
        is_turned: bool,
    ) -> Self {
        let has_surface = matches != Match::Number;
        let nothing = EditMesh::default();
        Self {
            mesh,
            other,
            matches,
            farthest: farthest.unwrap_or(FAR).clamp(0.0, FAR),
            is_turned,
            surface: MeshRays::whole(if has_surface { other } else { &nothing }),
        }
    }

    /// What each element of the mesh gets from the other one. It is nothing if all is too far.
    ///
    /// # Arguments
    ///
    /// * `domain` - The kind of elements.
    ///
    /// # Errors
    ///
    /// Fails if elements are found by their number, and the meshes do not have as many.
    pub fn of(&self, domain: Domain) -> Result<Vec<Mix>, ModifierError> {
        let [count, others] = [self.mesh, self.other].map(|mesh| mesh.count(domain));
        if self.matches == Match::Number {
            return match count == others {
                true if self.is_turned && domain == Domain::Corner => {
                    let corners = self.other.faces().flat_map(|face| face.indices().rev());
                    Ok(corners.map(Mix::copy).collect())
                }
                true => Ok((0..count as u32).map(Mix::copy).collect()),
                false => Err(ModifierError::new(
                    "both meshes need as many elements to find them by their number",
                )),
            };
        }
        Ok(match domain {
            Domain::Vertex => self.vertices(),
            Domain::Edge => self.edges(),
            Domain::Face => self.faces(),
            Domain::Corner => self.corners(),
        })
    }

    /// See [`of`](Self::of).
    fn vertices(&self) -> Vec<Mix> {
        let places = self.mesh.positions();
        if self.matches == Match::Surface && self.other.count(Domain::Face) > 0 {
            return in_parallel(places.len(), |vertex| {
                let point = self.surface.nearest(places[vertex], self.farthest);
                let parts = point.map(|point| point.vertices.into_iter().zip(point.shares));
                Mix::weighted(parts.into_iter().flatten())
            });
        }
        self.nearest(places, self.other.positions())
    }

    /// See [`of`](Self::of). An edge gets what the one with the closest middle has.
    fn edges(&self) -> Vec<Mix> {
        let middles = [self.mesh, self.other].map(|mesh| {
            let edges = mesh.edges().iter();
            let middles = edges.map(|[a, b]| mesh.position(*a).midpoint(mesh.position(*b)));
            middles.collect::<Vec<_>>()
        });
        self.nearest(&middles[0], &middles[1])
    }

    /// See [`of`](Self::of). A face gets what is the closest to its middle.
    fn faces(&self) -> Vec<Mix> {
        in_parallel(self.mesh.count(Domain::Face), |face| {
            let middle = self.mesh.face_center(face as u32);
            let point = self.surface.nearest(middle, self.farthest);
            point.map_or(Mix::nothing(), |point| Mix::copy(point.face))
        })
    }

    /// See [`of`](Self::of). The corners of a face can be on the line between two faces of the other mesh:
    /// the one that is on their side is taken.
    fn corners(&self) -> Vec<Mix> {
        let corners = in_parallel(self.mesh.count(Domain::Face), |index| {
            let middle = self.mesh.face_center(index as u32);
            let face = self.mesh.face(index as u32);
            let corners = face.vertices().map(|vertex| {
                let place = self.mesh.position(vertex);
                let point = self
                    .surface
                    .nearest(place.lerp(middle, TO_MIDDLE), self.farthest);
                let point = point.map(|point| point.moved_to(self.other, place));
                point.map_or(Mix::nothing(), |point| self.corner(&point))
            });
            corners.collect::<Vec<_>>()
        });
        corners.concat()
    }

    /// The corners of the other mesh that are around a place.
    ///
    /// # Arguments
    ///
    /// * `point` - The place, on the other mesh.
    fn corner(&self, point: &SurfacePoint) -> Mix {
        let face = self.other.face(point.face);
        let parts = face
            .vertices()
            .zip(face.indices())
            .filter_map(|(vertex, corner)| {
                let place = point.vertices.iter().position(|it| *it == vertex)?;
                Some((corner, point.shares[place]))
            });
        let mix = Mix::weighted(parts);
        match self.matches {
            Match::Nearest => mix
                .heaviest()
                .map_or(mix, |corner| Mix::copy(corner as u32)),
            _ => mix,
        }
    }

    /// A copy of the closest element for each one.
    ///
    /// # Arguments
    ///
    /// * `places` - Where the elements are.
    /// * `others` - Where the elements of the other mesh are.
    fn nearest(&self, places: &[Vec3], others: &[Vec3]) -> Vec<Mix> {
        let others = Nearest::new(others.iter().copied().zip(0..).collect());
        in_parallel(places.len(), |element| {
            let nearest = others.find(places[element], self.farthest);
            nearest.map_or(Mix::nothing(), Mix::copy)
        })
    }
}
