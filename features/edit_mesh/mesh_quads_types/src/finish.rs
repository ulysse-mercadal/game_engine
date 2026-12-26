use crate::faces::Squares;
use crate::lines::Lines;
use edit_mesh_types::{EditMesh, MeshBuilder, Mix};
use glam::Vec3;
use mesh_tools_types::{MeshRays, in_parallel};

/// How many times the vertices go toward the middle of the faces around them.
const TIMES: usize = 6;

/// How far they go each time, as a part of the way.
const STEP: f32 = 0.5;

impl Squares {
    /// Puts the vertices on a surface, as far from each other as they can be.
    ///
    /// # Arguments
    ///
    /// * `rays` - The surface.
    /// * `lines` - Its lines that stay.
    pub fn put_on(&mut self, rays: &MeshRays, lines: &Lines) {
        let nearest = |place: Vec3| rays.nearest(place, f32::MAX).map_or(place, |it| it.place);
        self.places = in_parallel(self.places.len(), |vertex| {
            let place = self.places[vertex];
            match self.lines[vertex] {
                Some(line) => lines.nearest(line, place),
                None => nearest(place),
            }
        });
        for _ in 0..TIMES {
            let goals = self.goals();
            self.places = in_parallel(self.places.len(), |vertex| {
                let place = self.places[vertex];
                match self.lines[vertex] {
                    Some(_) => place,
                    None => nearest(place.lerp(goals[vertex], STEP)),
                }
            });
        }
    }

    /// The mean of the middles of the faces around each vertex.
    fn goals(&self) -> Vec<Vec3> {
        let mut sums = vec![(Vec3::ZERO, 0.0); self.places.len()];
        for face in &self.faces {
            let middle = self.middle(face);
            for vertex in face {
                let (sum, count) = &mut sums[*vertex as usize];
                *sum += middle;
                *count += 1.0;
            }
        }
        sums.into_iter().map(|(sum, count)| sum / count).collect()
    }

    /// The middle of a face.
    ///
    /// # Arguments
    ///
    /// * `face` - Its vertices.
    fn middle(&self, face: &[u32; 4]) -> Vec3 {
        let places = face.iter().map(|vertex| self.places[*vertex as usize]);
        places.sum::<Vec3>() / 4.0
    }

    /// A mesh made of these squares. The vertices and the faces have the values of what is the closest in the mesh of the
    /// surface.
    ///
    /// # Arguments
    ///
    /// * `source` - This mesh.
    /// * `rays` - Its surface.
    pub fn mesh(&self, source: &EditMesh, rays: &MeshRays) -> EditMesh {
        let vertices = in_parallel(self.places.len(), |vertex| {
            let nearest = rays.nearest(self.places[vertex], f32::MAX);
            nearest.map_or_else(Mix::nothing, |it| {
                Mix::weighted(it.vertices.into_iter().zip(it.shares))
            })
        });
        let faces = in_parallel(self.faces.len(), |face| {
            let nearest = rays.nearest(self.middle(&self.faces[face]), f32::MAX);
            nearest.map_or_else(Mix::nothing, |it| Mix::copy(it.face))
        });
        let mut builder = MeshBuilder::new(source);
        for (place, from) in self.places.iter().zip(vertices) {
            builder.vertex(*place, from);
        }
        for (corners, from) in self.faces.iter().zip(faces) {
            let corners = corners.map(|corner| (corner, Mix::nothing()));
            builder.face(corners, from);
        }
        builder.finish()
    }
}
