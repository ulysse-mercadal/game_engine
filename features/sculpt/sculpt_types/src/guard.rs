use crate::symmetry::SideKey;
use crate::{Dab, SculptSurface};
use edit_mesh_types::Domain;
use glam::Vec3;
use mesh_tools_types::in_parallel;
use std::collections::HashMap;

/// How free a face has to be on all its corners to go in another group.
const HALF: f32 = 0.5;

/// Says what is free when a brush touches the surface for the first time.
pub type GuardEffect = fn(&GuardInput) -> Free;

/// Something that keeps a part of the surface from a brush, for a whole stroke.
#[derive(Clone, Copy, Debug)]
pub struct Guard {
    pub effect: GuardEffect,
    /// A number that the user chooses. Each guard gives it a meaning.
    pub value: f32,
}

/// What a guard looks at, on one side of the symmetry.
#[derive(Clone, Copy)]
pub struct GuardInput<'a> {
    pub surface: &'a SculptSurface,
    /// The face that is below the brush.
    pub face: u32,
    /// The way from the brush to the user, with a length of 1. Zero if nobody looks.
    pub view: Vec3,
    /// See [`Guard::value`].
    pub value: f32,
}

/// What a guard leaves to the brush.
#[derive(Clone, Debug, PartialEq)]
pub enum Free {
    /// How free each vertex is, from 0 for one that stays as it is, to 1.
    Vertices(Vec<f32>),
    /// Whether each face is. A vertex is free if a face around it is.
    Faces(Vec<bool>),
}

/// The guards of a stroke, with what they said.
#[derive(Default)]
pub(crate) struct Guards {
    all: Vec<Guard>,
    /// How free each element is, on each side of the symmetry. It does not change while the stroke goes on.
    known: HashMap<SideKey, Vec<f32>>,
}

impl GuardInput<'_> {
    /// Asks the same about each vertex.
    ///
    /// # Arguments
    ///
    /// * `free` - How free a vertex is.
    pub fn vertices(&self, free: impl Fn(u32) -> f32 + Sync) -> Free {
        let count = self.surface.mesh().count(Domain::Vertex);
        Free::Vertices(in_parallel(count, |vertex| free(vertex as u32)))
    }

    /// Asks the same about each face.
    ///
    /// # Arguments
    ///
    /// * `is_free` - Whether a face is free.
    pub fn faces(&self, is_free: impl Fn(u32) -> bool + Sync) -> Free {
        let count = self.surface.mesh().count(Domain::Face);
        Free::Faces(in_parallel(count, |face| is_free(face as u32)))
    }
}

impl Free {
    /// How free a vertex is, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `vertex` - The vertex.
    fn vertex(&self, surface: &SculptSurface, vertex: u32) -> f32 {
        match self {
            Self::Vertices(free) => free[vertex as usize].clamp(0.0, 1.0),
            Self::Faces(free) => {
                let mut faces = surface.topology().vertex_faces(vertex);
                share(faces.any(|face| free[face as usize]))
            }
        }
    }

    /// 1 if a face is free, and 0 if it is not.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `face` - The face.
    fn face(&self, surface: &SculptSurface, face: u32) -> f32 {
        share(match self {
            Self::Faces(free) => free[face as usize],
            Self::Vertices(free) => {
                let mut corners = surface.mesh().face(face).vertices();
                corners.all(|vertex| free[vertex as usize] >= HALF)
            }
        })
    }
}

impl Guards {
    /// Guards that did not say anything yet.
    ///
    /// # Arguments
    ///
    /// * `all` - The guards.
    pub fn new(all: Vec<Guard>) -> Self {
        Self {
            all,
            ..Self::default()
        }
    }

    /// Forgets the stroke, but not the guards.
    pub fn start_again(&mut self) {
        self.known.clear();
    }

    /// How free each vertex or each face is, from 0 to 1. `None` if all of them are.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `key` - The side of the symmetry.
    /// * `dab` - Where the brush is on this side.
    /// * `domain` - The elements that the brush changes, the same ones for the whole stroke.
    pub fn free(
        &mut self,
        surface: &SculptSurface,
        key: SideKey,
        dab: &Dab,
        domain: Domain,
    ) -> Option<&[f32]> {
        if self.all.is_empty() {
            return None;
        }
        if !self.known.contains_key(&key) {
            let input = GuardInput {
                surface,
                face: surface.nearest_face(dab.place.center, dab.place.radius)?,
                view: dab.place.view.normalize_or_zero(),
                value: 0.0,
            };
            self.known.insert(key, self.ask(&input, domain));
        }
        self.known.get(&key).map(Vec::as_slice)
    }

    /// Asks all the guards. What one of them keeps is not free.
    ///
    /// # Arguments
    ///
    /// * `input` - What they look at, without their numbers.
    /// * `domain` - The elements to ask about.
    fn ask(&self, input: &GuardInput, domain: Domain) -> Vec<f32> {
        let surface = input.surface;
        let answers = self.all.iter().map(|guard| {
            (guard.effect)(&GuardInput {
                value: guard.value,
                ..*input
            })
        });
        let answers: Vec<_> = answers.collect();
        in_parallel(surface.mesh().count(domain), |index| {
            let index = index as u32;
            let free = answers.iter().map(|free| match domain {
                Domain::Face => free.face(surface, index),
                _ => free.vertex(surface, index),
            });
            free.product()
        })
    }
}

/// 1 for what is free, and 0 for what is not.
///
/// # Arguments
///
/// * `is_free` - Whether it is free.
fn share(is_free: bool) -> f32 {
    f32::from(u8::from(is_free))
}

/// How far a point is below the middle of those around it, in lengths of the ways to them: below 0 for a bump.
///
/// # Arguments
///
/// * `place` - The point.
/// * `normal` - Where the surface looks there, with a length of 1.
/// * `around` - Its neighbors.
pub fn depth(place: Vec3, normal: Vec3, around: impl Iterator<Item = Vec3>) -> f32 {
    let ways = around.map(|other| other - place);
    let (way, length) = ways.fold((Vec3::ZERO, 0.0), |(sum, length), way| {
        (sum + way, length + way.length())
    });
    way.dot(normal) / length.max(f32::MIN_POSITIVE)
}
