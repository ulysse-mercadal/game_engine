use crate::SculptChange;
use crate::SculptSurface;
use crate::cloth::{ClothDrive, ClothFeel};
use crate::cloth_stroke::{ClothSide, ClothStroke};
use crate::cloth_work::ClothPull;
use crate::dab::{Dab, DabPlace, MaskSample, SculptSample, VertexShape, plane_of, way_along};
use crate::footprint::Footprint;
use crate::goal::{GoalInput, SculptGoal};
use crate::grip::{GripEffect, GripInput, Gripped};
use crate::groups::new_group;
use crate::guard::{Guard, Guards};
use crate::paint::{Coat, ColorEffect, ColorSample, Paint, PaintEffect, PaintInput};
use crate::pen::PenUse;
use crate::places::{Bounds, Places};
use crate::plane::{Planes, SculptPlane};
use crate::slide::Slide;
use crate::surface::compute;
use crate::symmetry::{SculptSymmetry, Side, SideKey};
use crate::texture::{SculptTexture, Trace};
use edit_mesh_types::Domain;
use glam::{Mat3, Vec3, Vec4};
use paint_types::Falloff;
use std::collections::HashMap;
use std::iter::Sum;
use std::ops::Mul;
use std::sync::Arc;

/// Where a brush that does not move yet goes. No axis of a mesh is that way, for it to be along few surfaces.
const ANY_WAY: Vec3 = Vec3::new(0.8, 0.36, 0.48);

/// How far a brush has to go to forget where it went before, in radiuses.
const TURN_LENGTH: f32 = 0.5;

/// How much longer cloth gets each time at most, as a part of its length.
const GROWTH: f32 = 0.2;

/// How far a brush moves a vertex where it is the strongest.
pub type SculptEffect = fn(&SculptSample, &Dab) -> Vec3;

/// How much a brush adds to the mask of a vertex where it is the strongest.
pub type MaskEffect = fn(&MaskSample, &Dab) -> f32;

/// What a brush changes in place of moving the surface.
#[derive(Clone, Copy, Debug)]
pub enum Mark {
    /// How much the vertices are kept from being sculpted.
    Mask(MaskEffect),
    /// The colors of the vertices.
    Color(ColorEffect),
    /// The same, with paint that covers what was there when the stroke started.
    Paint(PaintEffect),
    /// The group of the faces whose middle it touches, and of the one below its center. They all go in the same one: a new one, or the one below the
    /// first place of the brush if its strength is below 0.
    Group,
}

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

/// A brush that moves the surface as cloth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cloth {
    pub drive: ClothDrive,
    pub feel: ClothFeel,
}

/// What the user holds during a stroke.
#[derive(Clone, Copy, Debug)]
pub struct SculptBrush {
    pub effect: SculptEffect,
    pub reach: Reach,
    pub footprint: Footprint,
    /// What finds the vertices that it holds, if it is not its footprint. They then stay together: all of them count, on
    /// both sides, however hard the user pushes a pen.
    pub grip: Option<GripEffect>,
    /// What it changes in place of moving the surface, if it does not.
    pub mark: Option<Mark>,
    /// How it moves the surface if this is cloth. Only for a brush without [`mark`](Self::mark), and it then does not slide
    /// or do several passes.
    pub cloth: Option<Cloth>,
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
    /// Whether it needs the borders [between groups](SculptSample::along_groups).
    pub reads_groups: bool,
    /// Whether it only moves the vertices along the surface of the start, which keeps its shape.
    pub slides: bool,
    /// Whether it goes on from what it just did. Otherwise it is as strong on each vertex as it would be on the surface of
    /// the start, so that it does not get wider while it goes over the same place.
    pub builds_up: bool,
    /// What it paints with.
    pub paint: Paint,
    /// What gets weaker with [`DabPlace::pressure`].
    pub pen: PenUse,
    /// Where else it does the same.
    pub symmetry: SculptSymmetry,
}

/// What the brush holds on one side of the symmetry.
#[derive(Clone)]
struct Held {
    key: SideKey,
    dab: Dab,
    side: Side,
    /// How much of the effect is left, for a pen that is pushed softly.
    force: f32,
    /// The vertices that it touches.
    vertices: Vec<(u32, SculptSample)>,
}

/// Where the brush is on one side of the symmetry.
struct Placed {
    key: SideKey,
    side: Side,
    dab: Dab,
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
    groups: HashMap<u32, i32>,
}

/// A change of a surface that goes on for as long as the user holds the mouse.
pub struct SculptStroke {
    brush: SculptBrush,
    /// See [`SculptSymmetry::turns`].
    turns: Vec<Mat3>,
    /// The planes of the brush on each side of the symmetry.
    planes: HashMap<SideKey, Option<Planes>>,
    /// Empty until the brush touches something, and for the brushes that always touch what is below but do not move cloth.
    held: Vec<Held>,
    /// `None` until the brush touches something, and if it does not need it.
    start: Option<Start>,
    /// The vertex of the start that is close to each one that slid.
    slid_to: HashMap<u32, u32>,
    trace: Trace,
    /// The colors before the stroke of what is [`colored`](SculptSurface::colored) and changed since.
    old_colors: HashMap<u32, Vec4>,
    /// The paint on each vertex.
    coats: HashMap<u32, Coat>,
    /// What the brush takes along on each side of the symmetry.
    taken: HashMap<SideKey, Vec4>,
    /// Where the brush puts the faces, once it touched one.
    group: Option<i32>,
    texture: Option<SculptTexture>,
    /// `None` until the brush touches cloth.
    cloth: Option<ClothStroke>,
    pub(crate) guards: Guards,
    goal: Option<Arc<dyn SculptGoal>>,
    /// The box around all that the user sculpts, if the stroke only gets a part of it.
    pub(crate) limits: Option<[Vec3; 2]>,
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
            slid_to: HashMap::new(),
            trace: Trace::default(),
            old_colors: HashMap::new(),
            coats: HashMap::new(),
            taken: HashMap::new(),
            group: None,
            texture: None,
            cloth: None,
            guards: Guards::default(),
            goal: None,
            limits: None,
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

    /// The same, that leaves a part of the surface as it is.
    ///
    /// # Arguments
    ///
    /// * `guards` - What keeps it.
    pub fn with_guards(self, guards: Vec<Guard>) -> Self {
        Self {
            guards: Guards::new(guards),
            ..self
        }
    }

    /// The same, with where the vertices should be.
    ///
    /// # Arguments
    ///
    /// * `goal` - What knows it. `None` for a brush that does not ask for it.
    pub fn with_goal(self, goal: Option<Arc<dyn SculptGoal>>) -> Self {
        Self { goal, ..self }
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
        self.group = None;
        self.waiting = None;
        self.planes.clear();
        self.slid_to.clear();
        self.coats.clear();
        self.cloth = None;
        let colors: Vec<_> = self.old_colors.drain().collect();
        self.taken.clear();
        self.guards.start_again();
        let Some(before) = &mut self.before else {
            return SculptChange::default();
        };
        let mut moves: Vec<_> = before.places.drain().collect();
        moves.sort_unstable_by_key(|(vertex, _)| *vertex);
        let mask: Vec<_> = before.mask.drain().collect();
        surface.set_mask(&mask);
        let groups: Vec<_> = before.groups.drain().collect();
        surface.set_groups(&groups);
        SculptChange {
            moved: surface.move_vertices(&moves),
            colored: surface.set_colors(&colors),
            masked: mask.into_iter().map(|(vertex, _)| vertex).collect(),
            grouped: groups.into_iter().map(|(face, _)| face).collect(),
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
        let mut changed = SculptChange::default();
        for place in self.ready(place) {
            changed.extend(self.touch_now(surface, place));
        }
        changed
    }

    /// Does what is left once the user releases the brush. Returns the same as [`touch`](Self::touch).
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    pub fn end(&mut self, surface: &mut SculptSurface) -> SculptChange {
        let left = self.left();
        left.map_or_else(SculptChange::default, |place| {
            self.touch_now(surface, place)
        })
    }

    /// The places to touch now, once the brush goes to a new one: none while an image waits to know where to go.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the brush is.
    pub(crate) fn ready(&mut self, place: DabPlace) -> Vec<DabPlace> {
        let Some(first) = self.waiting.take() else {
            if self.has_to_wait() {
                self.waiting = Some(place);
                return Vec::new();
            }
            return vec![place];
        };
        self.trace.way = (place.center - first.center).normalize_or_zero();
        vec![first, place]
    }

    /// The place that still waits when the user releases the brush.
    pub(crate) fn left(&mut self) -> Option<DabPlace> {
        self.waiting.take()
    }

    /// The brush as hard as the user pushes it, with where it touches the surface.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the brush is.
    pub(crate) fn pushed(&self, place: DabPlace) -> (SculptBrush, DabPlace) {
        let place = DabPlace {
            radius: place.radius * self.brush.pen.radius(place.pressure),
            ..place
        };
        (self.brush.pushed(place.pressure), place)
    }

    /// The sides of the symmetry where a brush can touch the surface.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the brush is.
    /// * `limits` - The box around the surface, unless the stroke already knows [the whole one](Self::limits).
    pub(crate) fn sides_of(&self, place: &DabPlace, limits: [Vec3; 2]) -> Vec<(SideKey, Side)> {
        let limits = self.limits.unwrap_or(limits);
        self.brush.symmetry.sides(&self.turns, place, limits)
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
    pub(crate) fn touch_now(
        &mut self,
        surface: &mut SculptSurface,
        place: DabPlace,
    ) -> SculptChange {
        if let Some(texture) = self.texture.as_ref().filter(|_| self.trace.count == 0) {
            self.trace.on_screen = texture.size_on_screen(&place);
        }
        let (brush, place) = self.pushed(place);
        if brush.needs_start() && self.start.is_none() {
            self.start = Some(Start {
                positions: surface.mesh().positions().to_vec(),
                normals: surface.normals().to_vec(),
                bounds: surface.places().bounds.to_vec(),
            });
        }
        if let Some(cloth) = brush.cloth.filter(|_| brush.mark.is_none()) {
            return SculptChange {
                moved: self.drape(surface, &brush, &cloth, place),
                ..SculptChange::default()
            };
        }
        let moved = match (brush.mark, brush.reach) {
            (Some(Mark::Mask(effect)), _) => return self.protect(surface, &brush, place, effect),
            (Some(Mark::Color(effect)), _) => return self.color(surface, &brush, place, effect),
            (Some(Mark::Paint(effect)), _) => return self.paint(surface, &brush, place, effect),
            (Some(Mark::Group), _) => return self.group(surface, &brush, place),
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
        let mut moves = brush.moves(&held, effect);
        if brush.slides {
            moves = self.slide(surface, brush, &moves);
        }
        let mut changed = self.apply(surface, &moves);
        for _ in 1..brush.passes {
            look_again(surface, &mut held, self.goal.as_deref());
            changed.extend(self.apply(surface, &brush.moves(&held, effect)));
        }
        if brush.smoothing > 0.0 {
            changed.extend(self.finish(surface, brush.smoothing, held));
        }
        changed
    }

    /// Where vertices go in place of leaving the surface of the start.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds.
    /// * `moves` - Where each vertex would go.
    fn slide(
        &mut self,
        surface: &SculptSurface,
        brush: &SculptBrush,
        moves: &[(u32, Vec3)],
    ) -> Vec<(u32, Vec3)> {
        let Some(start) = &self.start else {
            return moves.to_vec();
        };
        let slide = Slide {
            surface,
            start: &start.positions,
            mirror: brush.symmetry.mirror,
            free: brush.symmetry.free(),
        };
        let near = |vertex: u32| self.slid_to.get(&vertex).copied().unwrap_or(vertex);
        let slid = compute(moves, |(vertex, goal)| {
            (vertex, slide.place(vertex, near(vertex), goal))
        });
        let reached = slid.iter().map(|(vertex, (_, near))| (*vertex, *near));
        self.slid_to.extend(reached);
        let places = slid.into_iter().map(|(vertex, (place, _))| (vertex, place));
        places.collect()
    }

    /// Changes the mask, and remembers what it was if the stroke can be taken back.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds, as hard as they push it.
    /// * `place` - Where the brush is.
    /// * `effect` - What it does.
    fn protect(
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

    /// Changes the colors, and remembers what they were if the stroke can be taken back.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds, as hard as they push it.
    /// * `place` - Where the brush is.
    /// * `effect` - What it does.
    fn color(
        &mut self,
        surface: &mut SculptSurface,
        brush: &SculptBrush,
        place: DabPlace,
        effect: ColorEffect,
    ) -> SculptChange {
        let held = self.hold(surface, brush, place);
        let mut changed = SculptChange::default();
        for _ in 0..brush.passes {
            let mut changes = Vec::new();
            for (vertex, coat) in colors(surface, &held, effect) {
                for element in surface.colored(vertex) {
                    let now = surface.own_color(element);
                    self.old_colors.entry(element).or_insert(now);
                    changes.push((element, now, coat.over(now)));
                }
            }
            changed.extend(color(surface, &changes));
        }
        changed
    }

    /// Lays paint. The color that was there before the stroke shows through it.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds, as hard as they push it.
    /// * `place` - Where the brush is.
    /// * `effect` - Gives the paint.
    fn paint(
        &mut self,
        surface: &mut SculptSurface,
        brush: &SculptBrush,
        place: DabPlace,
        effect: PaintEffect,
    ) -> SculptChange {
        let mut held = self.hold(surface, brush, place);
        held.retain(|held| !held.vertices.is_empty());
        let mut laid = HashMap::new();
        for held in &held {
            let below = mean_color(surface, held);
            let new = effect(&PaintInput {
                chosen: brush.paint.color.extend(1.0),
                below,
                taken: self.taken.get(&held.key).copied().unwrap_or(below),
                dab: &held.dab,
            });
            self.taken.insert(held.key, new.taken);
            laid.insert(held.key, new.coat(held.dab.share));
        }
        let strength = brush.strength.abs().min(1.0);
        let mut changes = Vec::new();
        for (vertex, _, coat) in merged(&held, |held, _, _| (Coat::default(), laid[&held.key])) {
            let all = self.coats.entry(vertex).or_default();
            *all = all.below(coat);
            for element in surface.colored(vertex) {
                let now = surface.own_color(element);
                let old = *self.old_colors.entry(element).or_insert(now);
                changes.push((element, now, brush.paint.over(old, *all, strength)));
            }
        }
        color(surface, &changes)
    }

    /// Puts the faces below the brush in a group, and remembers where they were if the stroke can be taken back.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds, as hard as they push it.
    /// * `place` - Where the brush is.
    fn group(
        &mut self,
        surface: &mut SculptSurface,
        brush: &SculptBrush,
        place: DabPlace,
    ) -> SculptChange {
        let group = match self.group {
            Some(group) => group,
            None => match first_group(surface, brush, &place) {
                Some(group) => *self.group.insert(group),
                None => return SculptChange::default(),
            },
        };
        let trace = self.advance(&place);
        let sides = self.sides(surface, brush, place, trace);
        let guards = &mut self.guards;
        let faces = sides.iter().flat_map(|Placed { key, dab, .. }| {
            let mut faces = brush.faces(surface, dab);
            guards.learn(surface, *key, &dab.place, Domain::Face);
            if let Some(free) = guards.free(*key) {
                faces.retain(|face| free[*face as usize] > 0.0);
            }
            faces
        });
        let mut faces: Vec<_> = faces.collect();
        faces.sort_unstable();
        faces.dedup();
        let old = |face: u32| surface.groups().map_or(0, |all| all[face as usize]);
        let changes = faces.into_iter().map(|face| (face, old(face)));
        let changes: Vec<_> = changes.filter(|(_, old)| *old != group).collect();
        if let Some(before) = &mut self.before {
            for (face, old) in &changes {
                before.groups.entry(*face).or_insert(*old);
            }
        }
        let grouped: Vec<_> = changes.into_iter().map(|(face, _)| face).collect();
        let changes: Vec<_> = grouped.iter().map(|face| (*face, group)).collect();
        surface.set_groups(&changes);
        SculptChange {
            grouped,
            ..SculptChange::default()
        }
    }

    /// Holds what was below the brush at the start of the stroke, and tells it where the brush went.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds, as hard as they push it.
    /// * `place` - Where the brush is.
    fn follow(&mut self, surface: &SculptSurface, brush: &SculptBrush, place: DabPlace) {
        if self.held.is_empty() {
            self.held = self.hold(surface, brush, place);
        }
        for held in &mut self.held {
            let place = place.on(&held.side);
            held.dab.place.motion = place.motion;
            held.dab.place.drag = place.drag;
            held.dab.place.turn = place.turn;
        }
    }

    /// Moves cloth, with the brush or by itself.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds, as hard as they push it.
    /// * `cloth` - What the cloth is.
    /// * `place` - Where the brush is.
    fn drape(
        &mut self,
        surface: &mut SculptSurface,
        brush: &SculptBrush,
        cloth: &Cloth,
        place: DabPlace,
    ) -> Vec<u32> {
        let work = self.cloth.take();
        let mut work = work.unwrap_or_else(|| ClothStroke::new(surface));
        let places = match brush.reach {
            Reach::Start => work.strides(place),
            Reach::Below | Reach::Along => vec![place],
        };
        let mut changed = Vec::new();
        for place in places {
            if brush.reach == Reach::Start {
                self.follow(surface, brush, place);
            } else {
                self.held = self.hold(surface, brush, place);
            }
            changed.extend(self.drape_once(surface, brush, cloth, &mut work));
        }
        self.cloth = Some(work);
        changed
    }

    /// Lets cloth move once, for what the brush holds now.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds, as hard as they push it.
    /// * `cloth` - What the cloth is.
    /// * `work` - The cloth itself.
    fn drape_once(
        &mut self,
        surface: &mut SculptSurface,
        brush: &SculptBrush,
        cloth: &Cloth,
        work: &mut ClothStroke,
    ) -> Vec<u32> {
        let sides = self.held.iter().filter(|held| !held.vertices.is_empty());
        let sides = sides.map(|held| ClothSide {
            key: held.key,
            side: held.side,
            dab: &held.dab,
            touched: held.touched().collect(),
            guarded: self.guards.free(held.key),
        });
        let sides: Vec<_> = sides.collect();
        work.follow(surface, &cloth.feel, &sides, brush.reach == Reach::Start);
        let pulls = brush.pulls(&self.held, cloth.drive);
        let radius = self.held.first().map_or(0.0, |held| held.dab.place.radius);
        let free = brush.symmetry.free();
        let moves = work.step(surface, &cloth.feel, &pulls, radius, free);
        let mut changed = self.apply(surface, &moves);
        if brush.smoothing > 0.0 {
            let mut held = self.held.clone();
            for held in &mut held {
                held.vertices.retain(|(vertex, _)| work.is_free(*vertex));
            }
            changed.extend(self.finish(surface, brush.smoothing, held));
        }
        changed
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
        self.follow(surface, brush, place);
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
        look_again(surface, &mut held, self.goal.as_deref());
        for held in &mut held {
            held.dab.strength = strength;
            held.force = 1.0;
        }
        self.apply(surface, &self.brush.moves(&held, smooth))
    }

    /// Goes to the next place. Returns what an image that follows the brush needs to know about it.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the brush is.
    fn advance(&mut self, place: &DabPlace) -> Trace {
        let motion = place.motion / place.radius.max(f32::MIN_POSITIVE);
        self.trace.way = turned(self.trace.way, motion);
        let trace = self.trace;
        self.trace.count += 1;
        trace
    }

    /// Where the brush is on each side of the symmetry that has something below it.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds, as hard as they push it.
    /// * `place` - What it touches.
    /// * `trace` - How it got there.
    fn sides(
        &mut self,
        surface: &SculptSurface,
        brush: &SculptBrush,
        place: DabPlace,
        trace: Trace,
    ) -> Vec<Placed> {
        let sides = self.sides_of(&place, surface.limits());
        let dabs = sides.into_iter().filter_map(|(key, side)| {
            let place = place.on(&side);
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
                turn: side.turn,
            };
            Some(Placed { key, side, dab })
        });
        dabs.collect()
    }

    /// What is below the brush on each side of the symmetry.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `brush` - What the user holds, as hard as they push it.
    /// * `place` - Where the brush is.
    fn hold(&mut self, surface: &SculptSurface, brush: &SculptBrush, place: DabPlace) -> Vec<Held> {
        let trace = self.advance(&place);
        let held_at = brush.held_at(place);
        let sides = self.sides(surface, brush, held_at, trace);
        let (start, texture) = (self.start.as_ref(), self.texture.as_ref());
        let goal = self.goal.as_deref();
        let guards = &mut self.guards;
        let held = sides.into_iter().map(|Placed { key, side, dab }| {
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
            let vertices = brush.reached(surface, places, seen);
            let mask = surface
                .mask()
                .filter(|_| !matches!(brush.mark, Some(Mark::Mask(_))));
            let laid = texture.map(|it| it.laid(side, held_at, dab.normal, trace));
            if guards.through.is_none() {
                guards.learn(surface, key, &dab.place, Domain::Vertex);
            }
            let guarded = guards.free(key);
            let weights = compute(&vertices, |(vertex, gripped)| {
                let index = vertex as usize;
                let (position, normal) = (places.positions[index], normals[index]);
                let free = mask.map_or(1.0, |mask| 1.0 - mask[index]);
                let guarded = guarded.as_ref().map_or(1.0, |all| all[index]);
                let distance = match gripped {
                    Some(gripped) => gripped.distance,
                    None => brush.footprint.distance(seen, position),
                };
                let weight = brush.weight(seen, distance, normal) * free * guarded;
                let laid = laid.as_ref().filter(|_| weight > 0.0);
                let (share, relief) = laid.map_or((1.0, None), |it| it.at(position, normal));
                let hinge = gripped.map(|it| it.hinge).unwrap_or_default();
                (vertex, weight * share, relief, hinge)
            });
            let touched = weights.into_iter().filter(|(_, weight, ..)| *weight > 0.0);
            let touched: Vec<_> = touched.collect();
            let first = start.filter(|_| brush.reads_start);
            let vertices = compute(&touched, |(vertex, weight, relief, hinge)| {
                let now = surface.shape(vertex);
                let first = first.map_or(now, |start| start.shape(surface, vertex));
                let sample = SculptSample {
                    now,
                    first,
                    weight,
                    relief,
                    along_groups: match brush.reads_groups {
                        true => surface.along_groups(vertex),
                        false => None,
                    },
                    goal: goal_of(goal, surface, vertex, &dab),
                    hinge,
                };
                (vertex, sample)
            });
            Held {
                key,
                dab,
                side,
                force: match brush.grip {
                    Some(_) => 1.0,
                    None => brush.pen.force(place.pressure),
                },
                vertices,
            }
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
    effect: impl Fn(&Held, u32, &SculptSample) -> (T, T) + Sync,
) -> Vec<(u32, T, T)>
where
    T: Copy + Send + Sum + Mul<f32, Output = T>,
{
    let changes = sides.iter().flat_map(|held| {
        compute(&held.vertices, |(vertex, sample)| {
            let (from, by) = effect(held, vertex, &sample);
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

/// Where a vertex should be. `None` if it is right, or if nothing knows it.
///
/// # Arguments
///
/// * `goal` - What knows it.
/// * `surface` - What the user sculpts.
/// * `vertex` - The vertex.
/// * `dab` - Where the brush is.
fn goal_of(
    goal: Option<&dyn SculptGoal>,
    surface: &SculptSurface,
    vertex: u32,
    dab: &Dab,
) -> Option<Vec3> {
    goal?.place(&GoalInput {
        surface,
        vertex,
        dab,
    })
}

/// Looks at the surface once it moved, without changing how strong the brush is on each vertex.
///
/// # Arguments
///
/// * `surface` - What the user sculpts.
/// * `held` - What is below the brush.
/// * `goal` - Where the vertices should be.
fn look_again(surface: &SculptSurface, held: &mut [Held], goal: Option<&dyn SculptGoal>) {
    for held in held {
        let vertices: Vec<_> = held.vertices.iter().map(|(vertex, _)| *vertex).collect();
        let shapes = compute(&vertices, |vertex| {
            (
                surface.shape(vertex),
                goal_of(goal, surface, vertex, &held.dab),
            )
        });
        for ((vertex, sample), (now, goal)) in held.vertices.iter_mut().zip(shapes) {
            sample.now = now;
            sample.goal = goal;
            if sample.along_groups.is_some() {
                sample.along_groups = surface.along_groups(*vertex);
            }
        }
    }
}

/// The mean color of what a brush touches on one side.
///
/// # Arguments
///
/// * `surface` - What the user sculpts.
/// * `held` - What it touches.
fn mean_color(surface: &SculptSurface, held: &Held) -> Vec4 {
    let mut sum = Vec4::ZERO;
    let mut total = 0.0;
    for (vertex, sample) in &held.vertices {
        sum += surface.color(*vertex) * sample.weight;
        total += sample.weight;
    }
    sum / total.max(f32::MIN_POSITIVE)
}

/// Gives new colors to a surface.
///
/// # Arguments
///
/// * `surface` - What the user sculpts.
/// * `changes` - What is [`colored`](SculptSurface::colored), with its color now and the new one.
fn color(surface: &mut SculptSurface, changes: &[(u32, Vec4, Vec4)]) -> SculptChange {
    let new = changes
        .iter()
        .filter(|(_, from, to)| from != to && to.is_finite());
    let new: Vec<_> = new.map(|(element, _, to)| (*element, *to)).collect();
    SculptChange {
        colored: surface.set_colors(&new),
        ..SculptChange::default()
    }
}

/// What comes over the colors of vertices.
///
/// # Arguments
///
/// * `surface` - What the user sculpts.
/// * `sides` - What the brush touches on each side.
/// * `effect` - What it does.
fn colors(surface: &SculptSurface, sides: &[Held], effect: ColorEffect) -> Vec<(u32, Coat)> {
    let changes = merged(sides, |held, vertex, sample| {
        let around = surface.neighbors(vertex).map(|next| {
            let way = surface.position(next) - sample.now.position;
            (way, surface.color(next))
        });
        let around: Vec<_> = around.collect();
        let sample = ColorSample {
            now: surface.color(vertex),
            around: &around,
        };
        (Coat::default(), effect(&sample, &held.dab).coat())
    });
    changes
        .into_iter()
        .map(|(vertex, _, coat)| (vertex, coat))
        .collect()
}

/// The group that a stroke gives to what it touches. `None` if it goes on with the one below the brush, and there is
/// nothing there.
///
/// # Arguments
///
/// * `surface` - What the user sculpts.
/// * `brush` - What the user holds.
/// * `place` - The first place of the brush.
fn first_group(surface: &SculptSurface, brush: &SculptBrush, place: &DabPlace) -> Option<i32> {
    let groups = surface.groups().unwrap_or_default();
    if brush.strength.is_sign_positive() {
        return Some(new_group(groups));
    }
    let face = surface.nearest_face(place.center, place.radius)?;
    Some(groups.get(face as usize).copied().unwrap_or(0))
}

impl SculptBrush {
    /// The faces whose middle a brush touches on one side, and the one below its center. Those that are fully protected
    /// are left out.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `dab` - Where the brush is.
    fn faces(&self, surface: &SculptSurface, dab: &Dab) -> Vec<u32> {
        let (mesh, mask) = (surface.mesh(), surface.mask());
        let is_free = |face: u32| {
            let mut vertices = mesh.face(face).vertices();
            mask.is_none_or(|mask| vertices.any(|vertex| mask[vertex as usize] < 1.0))
        };
        let faces = surface.places().faces(self.footprint.zone(dab));
        let touched = compute(&faces, |face| {
            let distance = self.footprint.distance(dab, mesh.face_center(face));
            self.weight(dab, distance, surface.face_normal(face)) > 0.0
        });
        let touched = faces.into_iter().zip(touched).filter(|(_, is_it)| *is_it);
        let below = surface.nearest_face(dab.place.center, dab.place.radius);
        let faces = touched.map(|(face, _)| face).chain(below);
        faces.filter(|face| is_free(*face)).collect()
    }

    /// The vertices that the brush can touch, with what its grip says about them if it has one.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `places` - Where the vertices are.
    /// * `dab` - Where the brush is.
    fn reached(
        &self,
        surface: &SculptSurface,
        places: &Places,
        dab: &Dab,
    ) -> Vec<(u32, Option<Gripped>)> {
        let Some(grip) = self.grip else {
            let vertices = places.vertices(self.footprint.zone(dab)).into_iter();
            return vertices.map(|vertex| (vertex, None)).collect();
        };
        let gripped = grip(&GripInput {
            surface,
            center: dab.place.center,
            radius: dab.place.radius,
            own: self.own,
        });
        let gripped = gripped.into_iter().map(|it| (it.vertex, Some(it)));
        gripped.collect()
    }

    /// What the brush touches: what is below it, or what is where it comes from.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the brush is.
    pub(crate) fn held_at(&self, place: DabPlace) -> DabPlace {
        match self.reach {
            Reach::Below | Reach::Start => place,
            Reach::Along => DabPlace {
                center: place.center - place.motion,
                ..place
            },
        }
    }

    /// Whether the stroke has to know what the surface was.
    fn needs_start(&self) -> bool {
        self.reads_start || self.slides || !self.builds_up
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
        let moves = merged(sides, |held, _, sample| {
            (sample.now.position, free * effect(sample, &held.dab))
        });
        let moves = moves
            .into_iter()
            .map(|(vertex, from, by)| (vertex, from + by));
        moves.filter(|(_, place)| place.is_finite()).collect()
    }

    /// What moves cloth.
    ///
    /// # Arguments
    ///
    /// * `sides` - What the brush touches on each side.
    /// * `drive` - How it moves it.
    fn pulls(&self, sides: &[Held], drive: ClothDrive) -> Vec<(u32, ClothPull)> {
        let growth = self.strength * self.share * GROWTH;
        let pulls = merged(sides, |held, _, sample| {
            let by = match drive {
                ClothDrive::Push | ClothDrive::Hold => (self.effect)(sample, &held.dab),
                ClothDrive::Grow => Vec3::ZERO,
            };
            (sample.now.position.extend(0.0), by.extend(1.0))
        });
        let pulls = pulls.into_iter().map(|(vertex, from, by)| {
            let pull = match drive {
                ClothDrive::Push => ClothPull::Push(by.truncate()),
                ClothDrive::Hold => ClothPull::Hold((from + by).truncate(), by.w),
                ClothDrive::Grow => ClothPull::Grow(growth * by.w),
            };
            (vertex, pull)
        });
        pulls.collect()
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
        let changes = merged(sides, |held, vertex, _| {
            let around = surface.neighbors(vertex).map(value);
            let (sum, count) = around.fold((0.0, 0.0), |(sum, count), it| (sum + it, count + 1.0));
            let now = value(vertex);
            let around = if count > 0.0 { sum / count } else { now };
            (now, effect(&MaskSample { now, around }, &held.dab))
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
    /// * `distance` - How far the vertex is from the center of the brush, from 0 to 1 at its border.
    /// * `normal` - Where the surface looks there.
    fn weight(&self, dab: &Dab, distance: f32, normal: Vec3) -> f32 {
        let looks = self.is_front_only && self.grip.is_none();
        let front = match looks && dab.place.view != Vec3::ZERO {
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

impl Held {
    /// The vertices that it touches, with how strong it is there.
    fn touched(&self) -> impl Iterator<Item = (u32, f32)> + '_ {
        let vertices = self.vertices.iter();
        vertices.map(|(vertex, sample)| (*vertex, sample.weight))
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
