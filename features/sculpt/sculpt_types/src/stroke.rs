use crate::SculptChange;
use crate::SculptSurface;
use crate::dab::{Dab, DabPlace, MaskSample, SculptSample, VertexShape, plane_of, way_along};
use crate::footprint::Footprint;
use crate::pen::PenUse;
use crate::places::{Bounds, Places};
use crate::plane::{Planes, SculptPlane};
use crate::surface::compute;
use crate::symmetry::{SculptSymmetry, Side, SideKey};
use crate::texture::{SculptTexture, Trace};
use glam::{Mat3, Vec3};
use paint_types::Falloff;
use std::collections::HashMap;
use std::iter::Sum;
use std::ops::Mul;

/// Where a brush that does not move yet goes. No axis of a mesh is that way, for it to be along few surfaces.
const ANY_WAY: Vec3 = Vec3::new(0.8, 0.36, 0.48);

/// How far a brush has to go to forget where it went before, in radiuses.
const TURN_LENGTH: f32 = 0.5;

/// How far a brush moves a vertex where it is the strongest.
pub type SculptEffect = fn(&SculptSample, &Dab) -> Vec3;

/// How much a brush adds to the mask of a vertex where it is the strongest.
pub type MaskEffect = fn(&MaskSample, &Dab) -> f32;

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
    /// What it does to the mask, in place of moving the surface.
    pub mask: Option<MaskEffect>,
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
    /// Whether it goes on from what it just did. Otherwise it is as strong on each vertex as it would be on the surface of
    /// the start, so that it does not get wider while it goes over the same place.
    pub builds_up: bool,
    /// What gets weaker with [`DabPlace::pressure`].
    pub pen: PenUse,
    /// Where else it does the same.
    pub symmetry: SculptSymmetry,
}

/// What the brush holds on one side of the symmetry.
#[derive(Clone)]
struct Held {
    dab: Dab,
    side: Side,
    /// How much of the effect is left, for a pen that is pushed softly.
    force: f32,
    /// The vertices that it touches.
    vertices: Vec<(u32, SculptSample)>,
}

/// What one side of the symmetry does to a vertex.
struct Change<T> {
    vertex: u32,
    from: T,
    by: T,
    weight: f32,
}

/// The surface when the stroke started.
struct Start {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    /// The box of each piece.
    bounds: Vec<Bounds>,
}

/// What the stroke changed, as it was before.
#[derive(Default)]
struct Before {
    places: HashMap<u32, Vec3>,
    mask: HashMap<u32, f32>,
}

/// A change of a surface that goes on for as long as the user holds the mouse.
pub struct SculptStroke {
    brush: SculptBrush,
    /// See [`SculptSymmetry::turns`].
    turns: Vec<Mat3>,
    /// The planes of the brush on each side of the symmetry.
    planes: HashMap<SideKey, Option<Planes>>,
    /// Empty until the brush touches something, and for the brushes that always touch what is below.
    held: Vec<Held>,
    /// `None` until the brush touches something, and if it does not need it.
    start: Option<Start>,
    trace: Trace,
    texture: Option<SculptTexture>,
    /// The first place of the brush, until the image that follows it knows where to go.
    waiting: Option<DabPlace>,
    /// `None` if the stroke is never taken back.
    before: Option<Before>,
}

impl SculptStroke {
    /// Starts a stroke. Nothing changes until the brush touches the surface.
    ///
    /// # Arguments
    ///
    /// * `brush` - What the user holds.
    pub fn new(brush: SculptBrush) -> Self {
        Self {
            turns: brush.symmetry.turns(),
            planes: HashMap::new(),
            brush,
            held: Vec::new(),
            start: None,
            trace: Trace::default(),
            texture: None,
            waiting: None,
            before: None,
        }
    }

    /// The same, for a stroke that can be [taken back](Self::take_back).
    ///
    /// # Arguments
    ///
    /// * `brush` - What the user holds.
    pub fn new_with_return(brush: SculptBrush) -> Self {
        Self {
            before: Some(Before::default()),
            ..Self::new(brush)
        }
    }

    /// The same, with an image.
    ///
    /// # Arguments
    ///
    /// * `texture` - The image. `None` for the same everywhere in the brush.
    pub fn with_texture(self, texture: Option<SculptTexture>) -> Self {
        Self { texture, ..self }
    }

    /// Makes the surface what it was at the start, for the brush to touch another place instead. Returns what is drawn in
    /// another way.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    pub fn take_back(&mut self, surface: &mut SculptSurface) -> SculptChange {
        self.held.clear();
        self.trace = Trace::default();
        self.waiting = None;
        self.planes.clear();
        let Some(before) = &mut self.before else {
            return SculptChange::default();
        };
        let mut moves: Vec<_> = before.places.drain().collect();
        moves.sort_unstable_by_key(|(vertex, _)| *vertex);
        let mask: Vec<_> = before.mask.drain().collect();
        surface.set_mask(&mask);
        SculptChange {
            moved: surface.move_vertices(&moves),
            masked: mask.into_iter().map(|(vertex, _)| vertex).collect(),
        }
    }

    /// Moves vertices, and remembers where they were if the stroke can be taken back.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `moves` - Where each vertex goes.
    fn apply(&mut self, surface: &mut SculptSurface, moves: &[(u32, Vec3)]) -> Vec<u32> {
        if let Some(before) = &mut self.before {
            for (vertex, _) in moves {
                before
                    .places
                    .entry(*vertex)
                    .or_insert_with(|| surface.position(*vertex));
            }
        }
        surface.move_vertices(moves)
    }

    /// Touches the surface. Returns what is drawn in another way.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `place` - Where the brush is.
    pub fn touch(&mut self, surface: &mut SculptSurface, place: DabPlace) -> SculptChange {
        let Some(first) = self.waiting.take() else {
            if self.has_to_wait() {
                self.waiting = Some(place);
                return SculptChange::default();
            }
            return self.touch_now(surface, place);
        };
        self.trace.way = (place.center - first.center).normalize_or_zero();
        let mut changed = self.touch_now(surface, first);
        changed.extend(self.touch_now(surface, place));
        changed
    }

    /// Does what is left once the user releases the brush. Returns the same as [`touch`](Self::touch).
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    pub fn end(&mut self, surface: &mut SculptSurface) -> SculptChange {
        let waiting = self.waiting.take();
        waiting.map_or_else(SculptChange::default, |place| {
            self.touch_now(surface, place)
        })
    }

    /// Whether the brush touches the surface for the first time, with an image that goes where the next one is.
    fn has_to_wait(&self) -> bool {
        let follows = |texture: &SculptTexture| texture.look.used().follows;
        let follows = self.texture.as_ref().is_some_and(follows);
        follows && self.trace.count == 0 && self.brush.reach != Reach::Start
    }

    /// Touches the surface, even if nobody knows where the brush goes yet. Returns the same as [`touch`](Self::touch).
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `place` - Where the brush is.
    fn touch_now(&mut self, surface: &mut SculptSurface, place: DabPlace) -> SculptChange {
        if let Some(texture) = self.texture.as_ref().filter(|_| self.trace.count == 0) {
            self.trace.on_screen = texture.size_on_screen(&place);
        }
        let brush = self.brush.pushed(place.pressure);
        let place = DabPlace {
            radius: place.radius * self.brush.pen.radius(place.pressure),
            ..place
        };
        if brush.needs_start() && self.start.is_none() {
            self.start = Some(Start {
                positions: surface.mesh().positions().to_vec(),
                normals: surface.normals().to_vec(),
                bounds: surface.places().bounds.to_vec(),
            });
        }
        let moved = match (brush.mask, brush.reach) {
            (Some(effect), _) => return self.paint(surface, &brush, place, effect),
            (None, Reach::Below | Reach::Along) => self.push(surface, &brush, place),
            (None, Reach::Start) => self.pull(surface, &brush, place),
        };
        SculptChange {
            moved,
            ..SculptChange::default()
        }
    }

    /// Moves what is below the brush now, then smooths it if the user wants that.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds, as hard as they push it.
    /// * `place` - Where the brush is.
    fn push(
        &mut self,
        surface: &mut SculptSurface,
        brush: &SculptBrush,
        place: DabPlace,
    ) -> Vec<u32> {
        let effect = brush.effect;
        let mut held = self.hold(surface, brush, place);
        let mut changed = self.apply(surface, &brush.moves(&held, effect));
        for _ in 1..brush.passes {
            look_again(surface, &mut held);
            changed.extend(self.apply(surface, &brush.moves(&held, effect)));
        }
        if brush.smoothing > 0.0 {
            changed.extend(self.finish(surface, brush.smoothing, held));
        }
        changed
    }

    /// Changes the mask, and remembers what it was if the stroke can be taken back.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds, as hard as they push it.
    /// * `place` - Where the brush is.
    /// * `effect` - What it does.
    fn paint(
        &mut self,
        surface: &mut SculptSurface,
        brush: &SculptBrush,
        place: DabPlace,
        effect: MaskEffect,
    ) -> SculptChange {
        let held = self.hold(surface, brush, place);
        let changes = brush.mask(surface, &held, effect);
        if let Some(before) = &mut self.before {
            let mask = surface.mask();
            for (vertex, _) in &changes {
                let value = mask.map_or(0.0, |mask| mask[*vertex as usize]);
                before.mask.entry(*vertex).or_insert(value);
            }
        }
        surface.set_mask(&changes);
        SculptChange {
            masked: changes.into_iter().map(|(vertex, _)| vertex).collect(),
            ..SculptChange::default()
        }
    }

    /// Moves what was below the brush at the start of the stroke.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds, as hard as they push it.
    /// * `place` - Where the brush is.
    fn pull(
        &mut self,
        surface: &mut SculptSurface,
        brush: &SculptBrush,
        place: DabPlace,
    ) -> Vec<u32> {
        if self.held.is_empty() {
            self.held = self.hold(surface, brush, place);
        }
        for held in &mut self.held {
            let place = place.on(&held.side);
            held.dab.place.motion = place.motion;
            held.dab.place.drag = place.drag;
            held.dab.place.turn = place.turn;
        }
        let mut changed = self.apply(surface, &brush.moves(&self.held, brush.effect));
        if brush.smoothing > 0.0 {
            let held = self.held.clone();
            changed.extend(self.finish(surface, brush.smoothing, held));
        }
        changed
    }

    /// Smooths what the brush just touched.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `strength` - How much, from 0 to 1.
    /// * `held` - What the brush touched.
    fn finish(
        &mut self,
        surface: &mut SculptSurface,
        strength: f32,
        mut held: Vec<Held>,
    ) -> Vec<u32> {
        look_again(surface, &mut held);
        for held in &mut held {
            held.dab.strength = strength;
            held.force = 1.0;
        }
        self.apply(surface, &self.brush.moves(&held, smooth))
    }

    /// What is below the brush on each side of the symmetry.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds, as hard as they push it.
    /// * `place` - Where the brush is.
    fn hold(&mut self, surface: &SculptSurface, brush: &SculptBrush, place: DabPlace) -> Vec<Held> {
        let motion = place.motion / place.radius.max(f32::MIN_POSITIVE);
        self.trace.way = turned(self.trace.way, motion);
        let (start, trace) = (self.start.as_ref(), self.trace);
        let texture = self.texture.as_ref();
        self.trace.count += 1;
        let held_at = match brush.reach {
            Reach::Below | Reach::Start => place,
            Reach::Along => DabPlace {
                center: place.center - place.motion,
                ..place
            },
        };
        let sides = brush
            .symmetry
            .sides(&self.turns, &held_at, surface.limits());
        let held = sides.into_iter().filter_map(|(key, side)| {
            let place = held_at.on(&side);
            let planes = self.planes.entry(key).or_default();
            let below = plane_of(surface, &place, &brush.plane)?;
            let [normal, middle] = brush.plane.follow(below, &place, side.turn, planes);
            let dab = Dab {
                place,
                normal,
                ahead: way_along(side.turn * trace.way, normal, side.turn * ANY_WAY),
                middle,
                strength: brush.strength,
                share: brush.share,
                own: brush.own,
                free: brush.symmetry.free(),
            };
            let old = start.filter(|_| !brush.builds_up);
            let old = old.map(|start| {
                (
                    start.places(surface),
                    &start.normals,
                    start.dab(surface, &dab),
                )
            });
            let now = (surface.places(), surface.normals(), dab);
            let (places, normals, seen) = match &old {
                Some((places, normals, dab)) => (places, &normals[..], dab),
                None => (&now.0, now.1, &now.2),
            };
            let vertices = brush.footprint.find(places, seen);
            let mask = surface.mask().filter(|_| brush.mask.is_none());
            let laid = texture.map(|it| it.laid(side, held_at, dab.normal, trace));
            let weights = compute(&vertices, |vertex| {
                let index = vertex as usize;
                let (position, normal) = (places.positions[index], normals[index]);
                let free = mask.map_or(1.0, |mask| 1.0 - mask[index]);
                let weight = brush.weight(seen, position, normal) * free;
                let laid = laid.as_ref().filter(|_| weight > 0.0);
                let (share, relief) = laid.map_or((1.0, None), |it| it.at(position, normal));
                (vertex, weight * share, relief)
            });
            let touched = weights.into_iter().filter(|(_, weight, _)| *weight > 0.0);
            let touched: Vec<_> = touched.collect();
            let first = start.filter(|_| brush.reads_start);
            let vertices = compute(&touched, |(vertex, weight, relief)| {
                let now = surface.shape(vertex);
                let first = first.map_or(now, |start| start.shape(surface, vertex));
                let sample = SculptSample {
                    now,
                    first,
                    weight,
                    relief,
                };
                (vertex, sample)
            });
            Some(Held {
                dab,
                side,
                force: brush.pen.force(place.pressure),
                vertices,
            })
        });
        held.collect()
    }
}

/// Where a brush goes once it moved again. It turns little by little, so that a hand that shakes does not count.
///
/// # Arguments
///
/// * `way` - Where it went before, with a length of 1. Zero if it did not move yet.
/// * `motion` - How far it just went, in radiuses.
fn turned(way: Vec3, motion: Vec3) -> Vec3 {
    let new = motion.normalize_or_zero();
    let share = (motion.length() / TURN_LENGTH).min(1.0);
    match way == Vec3::ZERO {
        true => new,
        false => way.lerp(new, share).normalize_or(way),
    }
}

/// What a brush does to each vertex that it touches: the vertex, what it is now, and what is added to it. Where several
/// sides of a symmetry touch the same one, it is between what each of them does, closer to the strongest, so that the
/// middle is not done twice and stays smooth.
///
/// # Arguments
///
/// * `sides` - What the brush touches on each side.
/// * `effect` - Gives what a vertex is now, and what the brush adds where it is the strongest.
fn merged<T>(
    sides: &[Held],
    effect: impl Fn(u32, &SculptSample, &Dab) -> (T, T) + Sync,
) -> Vec<(u32, T, T)>
where
    T: Copy + Send + Sum + Mul<f32, Output = T>,
{
    let changes = sides.iter().flat_map(|held| {
        compute(&held.vertices, |(vertex, sample)| {
            let (from, by) = effect(vertex, &sample, &held.dab);
            Change {
                vertex,
                from,
                by: by * (sample.weight * held.force),
                weight: sample.weight,
            }
        })
    });
    let mut changes: Vec<_> = changes.collect();
    if sides.len() > 1 {
        changes.sort_by_key(|change| change.vertex);
    }
    let changes = changes.chunk_by(|a, b| a.vertex == b.vertex).map(|all| {
        let by: T = all.iter().map(|change| change.by * change.weight).sum();
        let weight: f32 = all.iter().map(|change| change.weight).sum();
        let by = by * (1.0 / weight.max(f32::MIN_POSITIVE));
        (all[0].vertex, all[0].from, by)
    });
    changes.collect()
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
    /// Whether the stroke has to know what the surface was.
    fn needs_start(&self) -> bool {
        self.reads_start || !self.builds_up
    }

    /// The same, as hard as the user pushes it.
    ///
    /// # Arguments
    ///
    /// * `pressure` - See [`DabPlace::pressure`].
    fn pushed(&self, pressure: f32) -> Self {
        let share = |is_used: bool| if is_used { pressure } else { 1.0 };
        Self {
            smoothing: self.smoothing * share(self.pen.smoothing),
            hardness: self.hardness * share(self.pen.hardness),
            ..*self
        }
    }

    /// Where the vertices go.
    ///
    /// # Arguments
    ///
    /// * `sides` - What the brush touches on each side.
    /// * `effect` - What it does.
    fn moves(&self, sides: &[Held], effect: SculptEffect) -> Vec<(u32, Vec3)> {
        let free = self.symmetry.free();
        let moves = merged(sides, |_, sample, dab| {
            (sample.now.position, free * effect(sample, dab))
        });
        let moves = moves
            .into_iter()
            .map(|(vertex, from, by)| (vertex, from + by));
        moves.filter(|(_, place)| place.is_finite()).collect()
    }

    /// What the mask becomes.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `sides` - What the brush touches on each side.
    /// * `effect` - What it does.
    fn mask(&self, surface: &SculptSurface, sides: &[Held], effect: MaskEffect) -> Vec<(u32, f32)> {
        let mask = surface.mask();
        let value = |vertex: u32| mask.map_or(0.0, |mask| mask[vertex as usize]);
        let changes = merged(sides, |vertex, _, dab| {
            let around = surface.neighbors(vertex).map(value);
            let (sum, count) = around.fold((0.0, 0.0), |(sum, count), it| (sum + it, count + 1.0));
            let now = value(vertex);
            let around = if count > 0.0 { sum / count } else { now };
            (now, effect(&MaskSample { now, around }, dab))
        });
        let changes = changes.into_iter();
        let changes = changes.map(|(vertex, from, by)| (vertex, from, (from + by).clamp(0.0, 1.0)));
        let changes = changes.filter(|(_, from, to)| from != to && to.is_finite());
        changes.map(|(vertex, _, to)| (vertex, to)).collect()
    }

    /// How strong it is on a vertex, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `dab` - Where it is.
    /// * `position` - Where the vertex is.
    /// * `normal` - Where the surface looks there.
    fn weight(&self, dab: &Dab, position: Vec3, normal: Vec3) -> f32 {
        let distance = self.footprint.distance(dab, position);
        let front = match self.is_front_only && dab.place.view != Vec3::ZERO {
            true => normal.dot(dab.place.view).clamp(0.0, 1.0),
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
    /// Where the vertices were.
    ///
    /// # Arguments
    ///
    /// * `surface` - The surface now.
    fn places<'a>(&'a self, surface: &'a SculptSurface) -> Places<'a> {
        Places {
            bounds: &self.bounds,
            positions: &self.positions,
            ..surface.places()
        }
    }

    /// A brush at the same place of the surface of the start.
    ///
    /// # Arguments
    ///
    /// * `surface` - The surface now.
    /// * `dab` - Where the brush is now.
    fn dab(&self, surface: &SculptSurface, dab: &Dab) -> Dab {
        let mut old = *dab;
        let center = dab.place.center;
        if let Some(nearest) = surface.nearest(center, dab.place.radius) {
            old.place.center += self.positions[nearest as usize] - surface.position(nearest);
        }
        old
    }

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
