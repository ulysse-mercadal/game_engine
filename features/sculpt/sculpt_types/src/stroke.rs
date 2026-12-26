use crate::SculptSurface;
use crate::dab::{Dab, DabPlace, SculptSample, VertexShape, plane_of, way_along};
use crate::footprint::Footprint;
use crate::plane::{Planes, SculptPlane};
use crate::surface::compute;
use glam::Vec3;
use paint_types::Falloff;

/// Where a brush that does not move yet goes. No axis of a mesh is that way, for it to be along few surfaces.
const ANY_WAY: Vec3 = Vec3::new(0.8, 0.36, 0.48);

/// How far a brush moves a vertex where it is the strongest.
pub type SculptEffect = fn(&SculptSample, &Dab) -> Vec3;

/// What a brush touches while it moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// What is below it now, again and again.
    Below,
    /// The same, but it moves at the same distance from the user instead of on the surface, so that it can leave it. It
    /// touches what is where it comes from, to take it along.
    Along,
    /// What was below it at the start, always moved from where it was.
    Start,
}

/// What the user holds during a stroke.
#[derive(Clone, Copy, Debug)]
pub struct SculptBrush {
    pub effect: SculptEffect,
    pub reach: Reach,
    pub footprint: Footprint,
    /// How many times it does its effect each time that it touches the surface.
    pub passes: u32,
    pub falloff: Falloff,
    /// The part of the brush, from its center, where it is the strongest, from 0 to 1.
    pub hardness: f32,
    /// How much it smooths what it touches, from 0 to 1.
    pub smoothing: f32,
    /// Whether it does less on what does not face the user, and nothing behind.
    pub is_front_only: bool,
    pub plane: SculptPlane,
    /// See [`Dab::strength`].
    pub strength: f32,
    /// See [`Dab::share`].
    pub share: f32,
    /// See [`Dab::own`].
    pub own: [f32; 2],
    /// Whether the effect needs [`SculptSample::first`].
    pub reads_start: bool,
    /// The axes along which the other side is sculpted too.
    pub symmetry: [bool; 3],
}

/// What the brush holds on one side of the symmetry.
#[derive(Clone)]
struct Held {
    dab: Dab,
    side: Vec3,
    /// The vertices that it touches.
    vertices: Vec<(u32, SculptSample)>,
}

/// What one side of the symmetry does to a vertex.
struct Change {
    vertex: u32,
    from: Vec3,
    by: Vec3,
    weight: f32,
}

/// The surface when the stroke started.
struct Start {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
}

/// A change of a surface that goes on for as long as the user holds the mouse.
pub struct SculptStroke {
    brush: SculptBrush,
    /// 1 or -1 along each axis, for each side of the symmetry, with the planes of the brush there.
    sides: Vec<(Vec3, Option<Planes>)>,
    /// Empty until the brush touches something, and for the brushes that always touch what is below.
    held: Vec<Held>,
    /// `None` until the brush touches something, and if it does not need it.
    start: Option<Start>,
}

impl SculptStroke {
    /// Starts a stroke. Nothing changes until the brush touches the surface.
    ///
    /// # Arguments
    ///
    /// * `brush` - What the user holds.
    pub fn new(brush: SculptBrush) -> Self {
        let sides = sides(brush.symmetry).into_iter();
        Self {
            sides: sides.map(|side| (side, None)).collect(),
            brush,
            held: Vec::new(),
            start: None,
        }
    }

    /// Touches the surface. Returns the vertices that are drawn in another way, see
    /// [`move_vertices`](SculptSurface::move_vertices). One can be there several times.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `place` - Where the brush is.
    pub fn touch(&mut self, surface: &mut SculptSurface, place: DabPlace) -> Vec<u32> {
        if self.brush.reads_start && self.start.is_none() {
            self.start = Some(Start {
                positions: surface.mesh().positions().to_vec(),
                normals: surface.normals().to_vec(),
            });
        }
        match self.brush.reach {
            Reach::Below | Reach::Along => self.push(surface, place),
            Reach::Start => {
                if self.held.is_empty() {
                    self.held = self.hold(surface, place);
                }
                self.pull(surface, place)
            }
        }
    }

    /// Moves what is below the brush now, then smooths it if the user wants that.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `place` - Where the brush is.
    fn push(&mut self, surface: &mut SculptSurface, place: DabPlace) -> Vec<u32> {
        let effect = self.brush.effect;
        let mut held = self.hold(surface, place);
        let mut changed = surface.move_vertices(&moves(&held, effect));
        for _ in 1..self.brush.passes {
            look_again(surface, &mut held);
            changed.extend(surface.move_vertices(&moves(&held, effect)));
        }
        if self.brush.smoothing > 0.0 {
            changed.extend(self.finish(surface, held));
        }
        changed
    }

    /// Moves what was below the brush at the start of the stroke.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `place` - Where the brush is.
    fn pull(&mut self, surface: &mut SculptSurface, place: DabPlace) -> Vec<u32> {
        for held in &mut self.held {
            let mirrored = place.mirrored(held.side);
            held.dab.place.motion = mirrored.motion;
            held.dab.place.drag = mirrored.drag;
            held.dab.place.turn = mirrored.turn;
        }
        let mut changed = surface.move_vertices(&moves(&self.held, self.brush.effect));
        if self.brush.smoothing > 0.0 {
            changed.extend(self.finish(surface, self.held.clone()));
        }
        changed
    }

    /// Smooths what the brush just touched.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `held` - What the brush touched.
    fn finish(&self, surface: &mut SculptSurface, mut held: Vec<Held>) -> Vec<u32> {
        look_again(surface, &mut held);
        for held in &mut held {
            held.dab.strength = self.brush.smoothing;
        }
        surface.move_vertices(&moves(&held, smooth))
    }

    /// What is below the brush on each side of the symmetry.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `place` - Where the brush is.
    fn hold(&mut self, surface: &SculptSurface, place: DabPlace) -> Vec<Held> {
        let (brush, start) = (&self.brush, self.start.as_ref());
        let place = match brush.reach {
            Reach::Below | Reach::Start => place,
            Reach::Along => DabPlace {
                center: place.center - place.motion,
                ..place
            },
        };
        let held = self.sides.iter_mut().filter_map(|(side, planes)| {
            let place = place.mirrored(*side);
            let below = plane_of(surface, &place, &brush.plane)?;
            let [normal, middle] = brush.plane.follow(below, &place, *side, planes);
            let dab = Dab {
                place,
                normal,
                ahead: way_along(place.motion, normal, ANY_WAY * *side),
                middle,
                strength: brush.strength,
                share: brush.share,
                own: brush.own,
            };
            let vertices = brush.footprint.find(surface, &dab);
            let samples = compute(&vertices, |vertex| {
                let now = surface.shape(vertex);
                SculptSample {
                    now,
                    first: start.map_or(now, |start| start.shape(surface, vertex)),
                    weight: brush.weight(&dab, &now),
                }
            });
            let vertices = vertices.into_iter().zip(samples);
            Some(Held {
                dab,
                side: *side,
                vertices: vertices.filter(|(_, sample)| sample.weight > 0.0).collect(),
            })
        });
        held.collect()
    }
}

/// Looks at the surface once it moved, without changing how strong the brush is on each vertex.
///
/// # Arguments
///
/// * `surface` - What the user sculpts.
/// * `held` - What is below the brush.
fn look_again(surface: &SculptSurface, held: &mut [Held]) {
    for held in held {
        let vertices: Vec<_> = held.vertices.iter().map(|(vertex, _)| *vertex).collect();
        let shapes = compute(&vertices, |vertex| surface.shape(vertex));
        for ((_, sample), now) in held.vertices.iter_mut().zip(shapes) {
            sample.now = now;
        }
    }
}

impl SculptBrush {
    /// How strong it is on a vertex, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `dab` - Where it is.
    /// * `vertex` - The surface there.
    fn weight(&self, dab: &Dab, vertex: &VertexShape) -> f32 {
        let distance = self.footprint.distance(dab, vertex.position);
        let front = match self.is_front_only && dab.place.view != Vec3::ZERO {
            true => vertex.normal.dot(dab.place.view).clamp(0.0, 1.0),
            false => 1.0,
        };
        let soft = 1.0 - self.hardness;
        let weight = match self.footprint {
            _ if distance > 1.0 => 0.0,
            Footprint::Wide(_) => (2.0 - distance * 2.0).min(1.0),
            _ if distance <= self.hardness || soft <= 0.0 => (self.falloff)(0.0),
            _ => (self.falloff)((distance - self.hardness) / soft),
        };
        weight.clamp(0.0, 1.0) * front
    }
}

impl Start {
    /// What a vertex was.
    ///
    /// # Arguments
    ///
    /// * `surface` - The surface now.
    /// * `vertex` - The vertex.
    fn shape(&self, surface: &SculptSurface, vertex: u32) -> VertexShape {
        let position = self.positions[vertex as usize];
        let around = surface.around(vertex, &self.positions);
        VertexShape {
            position,
            normal: self.normals[vertex as usize],
            around: around.unwrap_or(position),
        }
    }
}

/// Moves a vertex toward its neighbors, for the brushes that remove relief.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
pub fn smooth(sample: &SculptSample, dab: &Dab) -> Vec3 {
    (sample.now.around - sample.now.position) * dab.strength
}

/// Where the vertices go. Where several sides of a symmetry touch the same one, it is between what each of them
/// does, closer to the strongest, so that the middle is not done twice and stays smooth.
///
/// # Arguments
///
/// * `sides` - What the brush touches on each side.
/// * `effect` - What it does.
fn moves(sides: &[Held], effect: SculptEffect) -> Vec<(u32, Vec3)> {
    let changes = sides.iter().flat_map(|held| {
        compute(&held.vertices, |(vertex, sample)| Change {
            vertex,
            from: sample.now.position,
            by: effect(&sample, &held.dab) * sample.weight,
            weight: sample.weight,
        })
    });
    let mut changes: Vec<_> = changes.collect();
    if sides.len() > 1 {
        changes.sort_by_key(|change| change.vertex);
    }
    let moves = changes.chunk_by(|a, b| a.vertex == b.vertex).map(|all| {
        let by: Vec3 = all.iter().map(|change| change.by * change.weight).sum();
        let weight: f32 = all.iter().map(|change| change.weight).sum();
        let by = by / weight.max(f32::MIN_POSITIVE);
        (all[0].vertex, all[0].from + by)
    });
    moves.filter(|(_, place)| place.is_finite()).collect()
}

/// Every side of a symmetry, the one of the brush first.
///
/// # Arguments
///
/// * `symmetry` - The axes that have two sides.
fn sides(symmetry: [bool; 3]) -> Vec<Vec3> {
    let mut sides = vec![Vec3::ONE];
    for (axis, _) in symmetry.iter().enumerate().filter(|(_, is_on)| **is_on) {
        let mut turned = sides.clone();
        turned.iter_mut().for_each(|side| side[axis] = -1.0);
        sides.extend(turned);
    }
    sides
}
