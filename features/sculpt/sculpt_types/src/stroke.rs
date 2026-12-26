use crate::SculptSurface;
use crate::dab::{Dab, DabPlace, SculptSample, plane_of};
use crate::surface::compute;
use glam::Vec3;
use paint_types::Falloff;

/// How far a brush moves a vertex where it is the strongest.
pub type SculptEffect = fn(&SculptSample, &Dab) -> Vec3;

/// What a brush touches while it moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// What is below it now, again and again.
    Below,
    /// What was below it at the start, always moved from where it was.
    Start,
}

/// What the user holds during a stroke.
#[derive(Clone, Copy, Debug)]
pub struct SculptBrush {
    pub effect: SculptEffect,
    pub reach: Reach,
    /// How many times it does its effect each time that it touches the surface.
    pub passes: u32,
    /// Whether the effect goes toward a place. Two sides of a symmetry that both touch a vertex do not go past it
    /// then.
    pub settles: bool,
    pub falloff: Falloff,
    /// See [`Dab::strength`].
    pub strength: f32,
    /// See [`Dab::share`].
    pub share: f32,
    /// The axes along which the other side is sculpted too.
    pub symmetry: [bool; 3],
}

/// How strong a brush is for a vertex, from 0 to 1.
type Weight = (u32, f32);

/// What the brush holds since the start of a stroke, on one side.
struct Held {
    dab: Dab,
    side: Vec3,
    /// The vertices with where they were.
    vertices: Vec<(Weight, SculptSample)>,
}

/// What one side of the symmetry does to a vertex.
struct Change {
    vertex: u32,
    from: Vec3,
    by: Vec3,
    weight: f32,
}

/// A change of a surface that goes on for as long as the user holds the mouse.
pub struct SculptStroke {
    brush: SculptBrush,
    /// 1 or -1 along each axis, for each side of the symmetry.
    sides: Vec<Vec3>,
    /// Empty until the brush touches something, and for the brushes that always touch what is below.
    held: Vec<Held>,
}

impl SculptStroke {
    /// Starts a stroke. Nothing changes until the brush touches the surface.
    ///
    /// # Arguments
    ///
    /// * `brush` - What the user holds.
    pub fn new(brush: SculptBrush) -> Self {
        Self {
            sides: sides(brush.symmetry),
            brush,
            held: Vec::new(),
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
        match self.brush.reach {
            Reach::Below => {
                let passes = 0..self.brush.passes;
                let changed = passes.flat_map(|_| self.push(surface, place));
                changed.collect()
            }
            Reach::Start => {
                if self.held.is_empty() {
                    self.held = self.hold(surface, place);
                }
                self.pull(surface, place)
            }
        }
    }

    /// Moves what is below the brush now.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `place` - Where the brush is.
    fn push(&self, surface: &mut SculptSurface, place: DabPlace) -> Vec<u32> {
        let moves = self.moves(&self.hold(surface, place));
        surface.move_vertices(&moves)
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
        }
        surface.move_vertices(&self.moves(&self.held))
    }

    /// What is below the brush on each side of the symmetry.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `place` - Where the brush is.
    fn hold(&self, surface: &SculptSurface, place: DabPlace) -> Vec<Held> {
        let held = self.sides.iter().map(|side| {
            let place = place.mirrored(*side);
            let vertices = surface.within(place.center, place.radius);
            let [normal, middle] = plane_of(surface, &place, &vertices);
            let dab = Dab {
                place,
                normal,
                middle,
                strength: self.brush.strength,
                share: self.brush.share,
            };
            let samples = compute(&vertices, |vertex| surface.sample(vertex));
            let weight = |vertex: u32| {
                let distance = surface.position(vertex).distance(place.center);
                let distance = distance / place.radius.max(f32::MIN_POSITIVE);
                (self.brush.falloff)(distance.min(1.0)).clamp(0.0, 1.0)
            };
            let weights = vertices.iter().map(|vertex| (*vertex, weight(*vertex)));
            Held {
                dab,
                side: *side,
                vertices: weights.zip(samples).collect(),
            }
        });
        held.collect()
    }

    /// Where the vertices go, with what all the sides do together.
    ///
    /// # Arguments
    ///
    /// * `sides` - What the brush touches on each side.
    fn moves(&self, sides: &[Held]) -> Vec<(u32, Vec3)> {
        let changes = sides.iter().flat_map(|held| {
            let vertices = held.vertices.iter();
            vertices.map(|((vertex, weight), sample)| Change {
                vertex: *vertex,
                from: sample.position,
                by: (self.brush.effect)(sample, &held.dab) * *weight,
                weight: *weight,
            })
        });
        let mut changes: Vec<_> = changes.collect();
        if sides.len() > 1 {
            changes.sort_by_key(|change| change.vertex);
        }
        let moves = changes.chunk_by(|a, b| a.vertex == b.vertex).map(|all| {
            let by: Vec3 = all.iter().map(|change| change.by).sum();
            let weight: f32 = all.iter().map(|change| change.weight).sum();
            let most = match self.brush.settles {
                true => weight.max(1.0),
                false => 1.0,
            };
            (all[0].vertex, all[0].from + by / most)
        });
        moves.filter(|(_, place)| place.is_finite()).collect()
    }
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
