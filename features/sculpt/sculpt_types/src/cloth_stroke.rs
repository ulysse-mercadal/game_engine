use crate::SculptSurface;
use crate::cloth::{ClothArea, ClothFeel};
use crate::cloth_work::{ClothPull, ClothShape, ClothStep, ClothWeb};
use crate::dab::{Dab, DabPlace};
use crate::surface::compute;
use crate::symmetry::{Side, SideKey};
use glam::{Mat3, Vec3};
use std::borrow::Cow;
use std::collections::HashSet;

/// How far what the user holds goes each time at most, in radiuses of the brush. The cloth has to follow little by little.
const STRIDE: f32 = 0.25;

/// The most times that the cloth moves when the brush does once.
const MOST_STRIDES: f32 = 64.0;

/// How far a vertex goes by itself each time at most, in radiuses of the brush.
const FARTHEST: f32 = 0.3;

/// The cloth that a stroke moves.
pub(crate) struct ClothStroke {
    web: ClothWeb,
    shape: ClothShape,
    /// The sides of the symmetry where the cloth can move.
    loose: HashSet<SideKey>,
    /// How far the brush went, and how far it turned.
    drag: Vec3,
    turn: f32,
}

/// What a brush does to cloth on one side of the symmetry.
pub(crate) struct ClothSide<'a> {
    pub key: SideKey,
    pub side: Side,
    pub dab: &'a Dab,
    /// What the brush touches, with how strong it is there, from 0 to 1.
    pub touched: Vec<(u32, f32)>,
    /// How much the guards let each vertex move, from 0 to 1. `None` for all of them.
    pub guarded: Option<Cow<'a, [f32]>>,
}

impl ClothSide<'_> {
    /// Where the brush is, wherever it started.
    ///
    /// # Arguments
    ///
    /// * `is_held` - Whether it always holds what it touched first.
    fn center(&self, is_held: bool) -> Vec3 {
        match is_held {
            true => self.dab.place.center + self.dab.place.drag,
            false => self.dab.place.center,
        }
    }

    /// How much each vertex around the brush can move as cloth, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `feel` - What the cloth is made of.
    /// * `center` - Where the brush is.
    fn free(&self, surface: &SculptSurface, feel: &ClothFeel, center: Vec3) -> Vec<(u32, f32)> {
        let radius = self.dab.place.radius;
        let mask = surface.mask();
        let near = surface.within(center, feel.distance(radius));
        let near = compute(&near, |vertex| {
            let index = vertex as usize;
            let masked = mask.map_or(0.0, |mask| mask[index]);
            let guarded = self.guarded.as_ref().map_or(1.0, |all| all[index]);
            let distance = surface.position(vertex).distance(center);
            let free = feel.freedom(distance, radius) * (1.0 - masked) * guarded;
            (vertex, free)
        });
        let all = near.into_iter().chain(self.touched.iter().copied());
        all.filter(|(vertex, _)| !feel.pins_border || !surface.is_on_border(*vertex))
            .collect()
    }

    /// Where a point would be on the side of the user.
    ///
    /// # Arguments
    ///
    /// * `point` - A point of this side.
    fn twin(&self, point: Vec3) -> Vec3 {
        self.side.turn.transpose() * (point - self.side.shift)
    }
}

impl ClothStroke {
    /// Cloth that does not move yet.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    pub fn new(surface: &SculptSurface) -> Self {
        let places = surface.mesh().positions();
        Self {
            web: ClothWeb::new(places),
            shape: ClothShape::new(places),
            loose: HashSet::new(),
            drag: Vec3::ZERO,
            turn: 0.0,
        }
    }

    /// The places that a brush that holds cloth goes through to reach a new one, for the cloth to have the time to follow.
    ///
    /// # Arguments
    ///
    /// * `place` - The new one.
    pub fn strides(&mut self, place: DabPlace) -> Vec<DabPlace> {
        let (drag, turn) = (self.drag, self.turn);
        (self.drag, self.turn) = (place.drag, place.turn);
        let stride = (place.radius * STRIDE).max(f32::MIN_POSITIVE);
        let way = drag.distance(place.drag) / stride;
        let count = way.max((place.turn - turn).abs() / STRIDE).ceil();
        let count = count.clamp(1.0, MOST_STRIDES) as u32;
        let strides = (1..=count).map(|step| {
            let share = step as f32 / count as f32;
            DabPlace {
                drag: drag.lerp(place.drag, share),
                turn: turn + (place.turn - turn) * share,
                ..place
            }
        });
        strides.collect()
    }

    /// Takes the surface as it is now, and lets it move where the brush is.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `feel` - What the cloth is made of.
    /// * `sides` - Where the brush is.
    /// * `is_held` - Whether it always holds what it touched first.
    pub fn follow(
        &mut self,
        surface: &SculptSurface,
        feel: &ClothFeel,
        sides: &[ClothSide],
        is_held: bool,
    ) {
        for vertex in self.web.moving() {
            self.shape.put(*vertex, surface.position(*vertex));
        }
        if feel.area == ClothArea::Brush {
            self.web.hold_all();
            self.loose.clear();
        }
        let mut new = Vec::new();
        for side in sides {
            if self.loose.insert(side.key) {
                let free = side.free(surface, feel, side.center(is_held));
                new.extend(self.web.loosen(&free));
            }
        }
        self.web.link(surface.mesh(), surface.topology(), &new);
        for vertex in new {
            let place = surface.position(vertex);
            let twins: Vec<_> = sides.iter().map(|side| side.twin(place)).collect();
            let normal = surface.normal(vertex);
            self.web.stir(&mut self.shape, vertex, normal, &twins);
        }
    }

    /// Lets the cloth move once. Returns where the vertices that moved are.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts, as it was given to [`follow`](Self::follow).
    /// * `feel` - What the cloth is made of.
    /// * `pulls` - What the brush does to the vertices.
    /// * `radius` - Its size.
    /// * `free` - 1 along the axes where the surface can move, and 0 along the others.
    pub fn step(
        &mut self,
        surface: &SculptSurface,
        feel: &ClothFeel,
        pulls: &[(u32, ClothPull)],
        radius: f32,
        free: Vec3,
    ) -> Vec<(u32, Vec3)> {
        let step = ClothStep {
            feel,
            pulls,
            axes: Mat3::from_diagonal(free),
            farthest: radius * FARTHEST,
        };
        self.web.step(&mut self.shape, &step);
        let moving = self.web.moving().iter();
        let moves = moving.map(|vertex| (*vertex, self.shape.places[*vertex as usize]));
        moves
            .filter(|(vertex, place)| *place != surface.position(*vertex))
            .collect()
    }

    /// Whether a vertex can move now.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn is_free(&self, vertex: u32) -> bool {
        self.web.is_free(vertex)
    }
}
