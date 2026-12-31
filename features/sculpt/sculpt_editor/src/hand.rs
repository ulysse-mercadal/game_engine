use crate::actions::{Sculpt, Sculpted};
use crate::change::ChangeSculpture;
use crate::cursor::{Cursor, draw, draw_others};
use crate::gesture::Gesture;
use crate::guards::guards_of;
use crate::pivot::KnownPivot;
use crate::remake::Remake;
use crate::sculptor::Sculptor;
use crate::settings::{ALL_AT_ONCE, Held, SculptSettings};
use crate::size::BrushSize;
use crate::steps::{LateSteps, LateWhen, Step, steps};
use crate::target::Target;
use crate::texture::{BrushImages, BrushTexture, Found, View, can_follow, reads_texture};
use crate::trail::{Method, Push, Touch, Trail};
use crate::whole_view::Whole;
use edit_mesh_types::EditMesh;
use editor_api::ActionRequest;
use editor_api::egui::{Color32, Event, Key, KeyboardShortcut, Modifiers, Pos2, Stroke, Ui};
use engine_api::ecs::{Entity, Resource};
use glam::{Vec2, Vec3};
use modeling_editor_types::ToolChoices;
use modeling_types::{SculptLook, SculptObject};
use paint_editor_types::{Adjusted, Adjusting, Move, draw_circles, is_pressed, resizing};
use scene_editor_types::ToolContext;
use sculpt_editor_types::{
    DetailUse, SculptBrushKind, SculptSections, area_tools, sculpt_brushes, sculpt_commands,
    sculpt_guards, sculpt_remakes,
};
use sculpt_types::{DabPlace, PenUse, Reach, SculptChange, SculptGoal, SculptStroke};
use std::sync::Arc;

/// How far the eye is without perspective, for each place of the surface to be seen the same way.
const FAR: f32 = 1e4;

/// The longest time that an airbrush makes up for after a slow frame, in seconds.
const LONG_FRAME: f32 = 0.1;

/// What the user is doing. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "sculpt.sculpting")]
pub struct Sculpting {
    stroke: Option<Active>,
    /// Where the button went down beside the surface, with the keys that were held. The stroke starts where the mouse
    /// meets it.
    waiting: Option<(Pos2, Modifiers)>,
    /// What the user did while the faces of the last stroke were prepared.
    late: LateSteps,
    /// The button that is down is for the brush, a filter or a handle.
    pub is_held: bool,
    /// How hard the user pushes the pen, from 0 to 1. 1 for a mouse.
    pressure: f32,
    /// The part of the view that the user is drawing.
    pub gesture: Option<Gesture>,
    /// What the user does to the whole surface.
    pub whole: Option<Whole>,
    pub pivot: Option<KnownPivot>,
    /// Whether the user places the pivot.
    pub is_placing: bool,
    /// What a brush went toward the last time, with its id.
    goal: Option<(&'static str, Arc<dyn SculptGoal>)>,
    /// How many strokes and filters were started.
    pub count: u32,
}

/// A stroke that goes on.
struct Active {
    stroke: SculptStroke,
    reach: Reach,
    /// What makes the same stroke, until now.
    action: Sculpt,
    trail: Trail,
    method: Method,
    size: BrushSize,
    pen: PenUse,
    /// The hardest that the user pushed the pen.
    pressure: f32,
    /// Where it touched the surface first.
    start: Cursor,
    /// The same on the screen.
    pressed: Pos2,
    /// Where the mouse was the last time.
    last: Pos2,
    /// How far it turned around the start, in radians.
    turn: f32,
    /// Whether the surface did not follow the mouse there yet.
    is_late: bool,
    /// What changed since the last frame.
    changed: SculptChange,
    frame: u64,
    /// The first one.
    first_frame: u64,
}

impl Sculpting {
    /// Whether the user is in the middle of a stroke, or of drawing a part of the view.
    pub fn is_busy(&self) -> bool {
        self.is_moving() || self.gesture.is_some() || self.is_placing
    }

    /// Whether the surface is not the one of the mesh for now.
    fn is_moving(&self) -> bool {
        self.stroke.is_some() || self.whole.is_some()
    }

    /// Forgets a stroke that cannot go on, such as when nothing is selected anymore. Returns whether there was one.
    pub fn give_up(&mut self) -> bool {
        self.is_held = false;
        self.waiting = None;
        self.late = LateSteps::default();
        self.gesture = None;
        self.is_placing = false;
        let is_whole = self.whole.take().is_some();
        self.stroke.take().is_some() || is_whole
    }
}

/// Everything that the brush needs for a frame.
pub struct Hand<'a, 'b> {
    /// Without what follows, that comes from its session.
    pub ctx: &'a mut ToolContext<'b>,
    pub settings: &'a mut SculptSettings,
    pub sculpting: &'a mut Sculpting,
    pub sculptor: &'a mut Sculptor,
    pub images: &'a mut BrushImages,
    pub target: &'a Target,
}

impl Hand<'_, '_> {
    /// Follows the mouse and the keyboard. Returns whether the mouse is for the brush.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    pub fn work(&mut self, ui: &Ui) -> bool {
        let shown = SculptObject(Some(self.target.object));
        self.ctx.commands.hold(shown);
        self.check_stroke(ui);
        self.check_whole(ui);
        let is_ready = self.sculpting.is_moving() || self.follow_mesh();
        self.take_tools(ui);
        let is_given_up = ui.input(|input| input.key_pressed(Key::Escape));
        if is_given_up || self.settings.held != Held::Brush {
            self.sculpting.late = LateSteps::default();
        }
        if self.follow_free(ui) {
            return true;
        }
        if let Some(tool) = self.settings.held_area(self.ctx.extensions) {
            if !is_ready {
                ui.ctx().request_repaint();
            }
            return self.draw_area(ui, &tool, is_ready);
        }
        self.sculpting.gesture = None;
        if self.place_pivot(ui, is_ready) {
            return true;
        }
        if let Held::Transform(tool) = self.settings.held
            && is_ready
        {
            return self.draw_transform(ui, tool);
        }
        let spread = self.settings.held_spread(self.ctx.extensions);
        if let Some(spread) = spread.filter(|_| is_ready) {
            return self.draw_spread(ui, &spread);
        }
        let filter = self.settings.held_filter(self.ctx.extensions);
        if let Some(filter) = filter.filter(|_| is_ready) {
            return self.draw_filter(ui, &filter);
        }
        if !is_ready {
            self.sculpting.waiting = None;
            let was_held = std::mem::take(&mut self.sculpting.is_held);
            if let Some(when) = self.catching_up() {
                self.sculpting.late.add(steps(ui, self.ctx.view), when);
                self.sculpting.is_held = self.sculpting.late.is_held();
            }
            self.point(ui, false);
            ui.ctx().request_repaint();
            return was_held || self.sculpting.is_held;
        }
        let Some(kind) = self.settings.kind(self.ctx.extensions) else {
            return false;
        };
        if self.adjust(ui, &kind) {
            return true;
        }
        self.follow_images();
        let was_held = self.sculpting.is_held;
        self.follow(ui);
        let is_down = ui.input(|input| input.pointer.primary_down());
        if !is_down {
            self.end_stroke();
        }
        self.wait(ui);
        self.show();
        let is_taken = was_held || self.sculpting.is_held;
        self.sculpting.is_held &= is_down;
        if let Some(pointer) = self.ctx.view.hover_pos() {
            self.keys(ui, &kind, pointer);
            self.draw_brush(ui, &kind, pointer);
        }
        is_taken
    }

    /// Takes the tool whose key was just pressed over the view, or goes back to the brush if the user holds it already.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the keyboard.
    fn take_tools(&mut self, ui: &Ui) {
        let is_busy = self.sculpting.is_busy() || self.settings.adjusting.is_some();
        if self.ctx.view.hover_pos().is_none() || is_busy {
            return;
        }
        let settings = &mut *self.settings;
        for tool in area_tools(self.ctx.extensions) {
            let is_pressed = |key: Key| is_pressed(ui, Modifiers::NONE, key);
            if tool.key.is_some_and(is_pressed) {
                let tool_held = Held::Area(tool.id.to_owned());
                settings.held = match settings.held == tool_held {
                    true => Held::Brush,
                    false => tool_held,
                };
                settings.area.shape = tool.shapes[0];
            }
        }
    }

    /// Makes the surface the one of the object, with the pivot that the user placed on it. Returns whether it is ready.
    fn follow_mesh(&mut self) -> bool {
        let (is_ready, moved) = self.sculptor.follow(self.ctx.world, self.target);
        if let Some(moved) = moved {
            self.ctx.commands.preview(moved);
        }
        let placed = self.settings.pivot.placed.as_mut();
        let placed = placed.filter(|placed| is_ready && placed.object == self.target.object);
        if let Some(placed) = placed {
            placed.follow(&self.target.mesh);
        }
        is_ready
    }

    /// Reads the images of the brushes that a stroke can start with, for it not to wait.
    fn follow_images(&mut self) {
        let kinds = [false, true].map(|is_quick| self.held_kind(is_quick));
        let images = kinds.into_iter().flatten();
        let images = images.map(|kind| self.settings.of(&kind).texture.image);
        let images: Vec<_> = images.collect();
        self.images.keep(&images);
        for path in &images {
            self.images.find(self.ctx.world, path);
        }
    }

    /// Lets the mouse change the size or the strength, after F. Returns whether it does.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `kind` - The current brush.
    fn adjust(&mut self, ui: &Ui, kind: &SculptBrushKind) -> bool {
        let Some(adjusting) = self.settings.adjusting else {
            return false;
        };
        let new = adjusting.follow(ui);
        match adjusting.value {
            Adjusted::Strength => self.settings.of_mut(kind).strength = new.value,
            Adjusted::Radius => {
                let point = self.point_at(adjusting.start);
                let size = self.settings.size_mut(kind);
                size.set_on_screen(new.value, point.unwrap_or(size.meters / new.value));
            }
        }
        if new.is_over {
            self.settings.adjusting = None;
            self.sculpting.is_held = true;
        }
        self.ctx.commands.hold_shortcuts();
        let strength = self.settings.of(kind).strength;
        let painter = ui.painter_at(self.ctx.view.rect);
        let size = self.settings.size(kind);
        let radius = self.radius_at(adjusting.start, &size);
        draw_circles(&painter, adjusting.start, radius, strength);
        true
    }

    /// The length of one point of the screen in the scene, on the surface or as far as the object is. `None` if the object
    /// is behind the eye.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is on the screen.
    fn point_at(&mut self, place: Pos2) -> Option<f32> {
        let cursor = self.cursor(place, &BrushSize::default());
        let object = self.target.space.to_world.translation.into();
        let center = cursor.map_or(object, |cursor| cursor.center);
        self.ctx.projection.length_at(center)
    }

    /// A size on the screen.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is on the screen.
    /// * `size` - The size.
    fn radius_at(&mut self, place: Pos2, size: &BrushSize) -> f32 {
        let point = self.point_at(place);
        point.map_or(size.points, |point| size.on_screen(point))
    }

    /// Takes the stroke back if the user presses Escape, and forgets it if the view was hidden meanwhile or
    /// something else changed the mesh.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the keyboard.
    fn check_stroke(&mut self, ui: &Ui) {
        let Some(active) = &mut self.sculpting.stroke else {
            return;
        };
        let frame = ui.ctx().cumulative_frame_nr();
        let is_next = active.frame + 1 >= frame;
        active.frame = frame;
        let clay = self.sculptor.clay();
        let clay = clay.filter(|clay| Arc::ptr_eq(clay.mesh(), &self.target.mesh));
        let Some(clay) = clay.filter(|_| is_next) else {
            self.sculpting.give_up();
            let unknown = self.sculptor.start_again();
            return self.ctx.commands.preview(unknown);
        };
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            let before = match clay.is_fine() {
                true => self.sculptor.start_again(),
                false => clay.take_back(),
            };
            self.ctx.commands.preview(before);
            self.sculpting.stroke = None;
        }
        self.ctx.commands.hold_shortcuts();
    }

    /// Does what the mouse did since the last frame. What starts on something over the view is left out.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    fn follow(&mut self, ui: &Ui) {
        let now = self.late_when(self.target.mesh.clone());
        let mut all = self.sculpting.late.take(&now);
        all.extend(steps(ui, self.ctx.view));
        for (index, step) in all.iter().enumerate() {
            if let Some(when) = self.catching_up() {
                return self.sculpting.late.add(all.split_off(index), when);
            }
            self.follow_step(ui, step);
        }
        self.start_late(ui);
    }

    /// Does something that the mouse did.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `step` - What it did.
    fn follow_step(&mut self, ui: &Ui, step: &Step) {
        let Step {
            go,
            pressure,
            is_ours,
        } = *step;
        self.sculpting.pressure = pressure.unwrap_or(self.sculpting.pressure);
        if let Move::Press(place, modifiers) = go {
            self.end_stroke();
            self.sculpting.pressure = pressure.unwrap_or(1.0);
            self.sculpting.waiting = (is_ours && !modifiers.alt).then_some((place, modifiers));
        }
        if self.sculpting.waiting.is_some() {
            self.start(ui, go.place());
        }
        self.go_to(go.place());
        if matches!(go, Move::Release(_)) {
            self.end_stroke();
        }
    }

    /// What the user works with while the faces that the last stroke changed are not ready to be sculpted. `None` once they
    /// are.
    fn catching_up(&mut self) -> Option<LateWhen> {
        let made = self.sculptor.clay()?.made()?.clone();
        Some(self.late_when(made))
    }

    /// What the user works with.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What they sculpt.
    fn late_when(&self, mesh: Arc<EditMesh>) -> LateWhen {
        LateWhen {
            view: self.view(),
            brush: self.settings.brush.clone(),
            mesh,
        }
    }

    /// Starts a stroke that waited for the image of its brush, even if the mouse does not move.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    fn start_late(&mut self, ui: &Ui) {
        let place = ui.input(|input| input.pointer.latest_pos());
        let Some(place) = place.filter(|_| self.sculpting.waiting.is_some()) else {
            return;
        };
        self.start(ui, place);
        self.go_to(place);
    }

    /// Starts a stroke if the surface is there. With Shift, the brush is the one that smooths, and with Ctrl it does
    /// the opposite.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `place` - Where the mouse is.
    fn start(&mut self, ui: &Ui, place: Pos2) {
        let Some((pressed, modifiers)) = self.sculpting.waiting else {
            return;
        };
        let current = self.settings.kind(self.ctx.extensions);
        let Some((kind, current)) = self.held_kind(modifiers.shift).zip(current) else {
            return;
        };
        let size = self.settings.size(&current);
        let Some(cursor) = self.cursor(place, &size) else {
            return;
        };
        let mut settings = self.settings.of(&kind);
        if !reads_texture(&kind) {
            settings.texture = BrushTexture::default();
        }
        let pattern = match self.images.find(self.ctx.world, &settings.texture.image) {
            Found::Ready(pattern) => Some(pattern),
            Found::Soon => return ui.ctx().request_repaint(),
            Found::Nothing | Found::Broken => {
                settings.texture = BrushTexture::default();
                None
            }
        };
        if kind.reach != Reach::Below {
            settings.trail.method = Method::Spaced;
            settings.trail.jitter = 0.0;
            settings.trail.dash_share = 1.0;
        }
        let method = settings.trail.method;
        settings.pen.radius &= method != Method::Anchored;
        settings.texture.look.follows &= can_follow(&kind, method);
        let push = self.push(place, &size, settings.pen);
        let mut trail = Trail::new(settings.trail, settings.spacing, push);
        if method == Method::Line {
            trail.go_to(on_screen(pressed), push);
        }
        if !method.is_spaced() {
            settings.spacing = ALL_AT_ONCE;
        }
        settings.is_inverted ^= modifiers.command;
        let symmetry = self.settings.symmetry;
        let extensions = self.ctx.extensions;
        let mut brush = settings.held(&kind, extensions, &self.target.space, symmetry);
        let color = self.settings.colors[settings.color_index()];
        brush.paint = settings.paint(extensions, color);
        let detail = &self.settings.detail;
        let is_fine = kind.detail == DetailUse::Only || (detail.is_on && kind.can_refine());
        let detail = (is_fine && !method.is_single() && !self.target.sculpture.has_modifier())
            .then(|| detail.of_stroke());
        brush.builds_up |= detail.is_some();
        let mut action = Sculpt::new(self.target.object, &kind, &settings, self.settings);
        let falloff = settings.falloff(extensions);
        action.falloff = falloff.map(|shape| shape.id.to_owned());
        let blend = settings.blend(extensions);
        action.blend = blend.map(|mode| mode.id.to_owned());
        action.eye = Some(self.ctx.projection.eye_place().unwrap_or_else(|| {
            let ray = self.ctx.projection.ray(place);
            cursor.center - ray.direction * FAR
        }));
        action.view = Some(self.view());
        let last = self.sculpting.goal.take();
        let last = last.filter(|(brush, _)| *brush == kind.id).map(|it| it.1);
        let goal = self
            .target
            .goal(&kind, self.ctx.world, extensions, last.as_ref());
        let goal = match goal {
            Ok(goal) => goal,
            Err(_) => {
                self.sculpting.waiting = None;
                return self.ctx.commands.act(&action);
            }
        };
        self.sculpting.goal = goal.clone().map(|goal| (kind.id, goal));
        action.detail = detail;
        if action.detail.is_some() && !self.refine() {
            return;
        }
        self.sculpting.count = self.sculpting.count.wrapping_add(1);
        action.seed = self.sculpting.count;
        let known = sculpt_guards(extensions);
        let look = settings.texture.look(&kind);
        let texture = pattern.map(|pattern| action.laid(pattern, look, &self.target.space));
        let stroke = match method.is_single() {
            true => SculptStroke::new_with_return(brush),
            false => SculptStroke::new(brush),
        };
        action.guards.retain(|used| used.is_in(&known));
        let guards = guards_of(&known, &action.guards);
        self.sculpting.is_held = true;
        self.sculpting.waiting = None;
        self.sculpting.stroke = Some(Active {
            stroke: stroke
                .with_texture(texture)
                .with_guards(guards)
                .with_goal(goal),
            reach: kind.reach,
            action,
            trail,
            method,
            size,
            pen: settings.pen,
            pressure: 0.0,
            start: cursor,
            pressed: place,
            last: place,
            turn: 0.0,
            is_late: false,
            changed: SculptChange::default(),
            frame: ui.ctx().cumulative_frame_nr(),
            first_frame: ui.ctx().cumulative_frame_nr(),
        });
    }

    /// Lets the stroke that starts change the faces. Returns whether it can.
    fn refine(&mut self) -> bool {
        let clay = self.sculptor.clay();
        let drawn = clay.and_then(|clay| clay.refine(self.ctx.world, self.target.object));
        let can_refine = drawn.is_some();
        if let Some(drawn) = drawn {
            self.ctx.commands.preview(drawn);
        }
        can_refine
    }

    /// How the user sees the world.
    pub fn view(&self) -> View {
        let projection = self.ctx.projection;
        View {
            from: projection.eye().place.translation.into(),
            ahead: projection.forward(),
            up: projection.up(),
            is_flat: projection.eye_place().is_none(),
        }
    }

    /// How the user holds the brush.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is on the screen.
    /// * `size` - The one of the brush.
    /// * `pen` - What a pen changes.
    fn push(&mut self, place: Pos2, size: &BrushSize, pen: PenUse) -> Push {
        let pressure = self.sculpting.pressure;
        Push {
            radius: self.radius_at(place, size) * pen.radius(pressure),
            pressure,
        }
    }

    /// The current brush, or the one that comes with Shift.
    ///
    /// # Arguments
    ///
    /// * `is_quick` - Whether Shift is held.
    fn held_kind(&self, is_quick: bool) -> Option<SculptBrushKind> {
        let mut all = sculpt_brushes(self.ctx.extensions).into_iter();
        let current = self.settings.kind(self.ctx.extensions)?;
        let is_wanted = |kind: &SculptBrushKind| kind.id == current.with_shift;
        let quick = is_quick.then(|| all.find(is_wanted)).flatten();
        Some(quick.unwrap_or(current))
    }

    /// The surface at a place of the screen. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    /// * `size` - The one of the brush.
    pub fn cursor(&mut self, place: Pos2, size: &BrushSize) -> Option<Cursor> {
        let clay = self.sculptor.clay()?;
        if clay.made().is_some() {
            return None;
        }
        let space = &self.target.space;
        Cursor::find(clay, space, self.ctx.projection, place, size)
    }

    /// Where the symmetry also puts the brush, in the world.
    ///
    /// # Arguments
    ///
    /// * `cursor` - Where the user holds it.
    fn others(&mut self, cursor: &Cursor) -> Vec<Vec3> {
        let space = &self.target.space;
        let symmetry = space.symmetry(self.settings.symmetry);
        let Some(clay) = self.sculptor.clay() else {
            return Vec::new();
        };
        let place = space.dab(DabPlace {
            center: cursor.center,
            radius: cursor.radius,
            ..DabPlace::default()
        });
        let others = symmetry.others(clay.limits(), &place).into_iter();
        others
            .map(|place| space.to_world.transform_point3(place))
            .collect()
    }

    /// Moves the brush of the stroke, if there is one.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it goes on the screen.
    fn go_to(&mut self, place: Pos2) {
        let Some(mut active) = self.sculpting.stroke.take() else {
            return;
        };
        active.turn += turn_between(active.pressed, [active.last, place]);
        active.last = place;
        active.pressure = active.pressure.max(self.sculpting.pressure);
        if active.reach == Reach::Start || active.method.is_single() {
            active.is_late = true;
        } else {
            let push = self.push(place, &active.size, active.pen);
            let places = active.trail.go_to(on_screen(place), push);
            self.touch_all(&mut active, &places);
        }
        self.sculpting.stroke = Some(active);
    }

    /// Lets an airbrush go on while the mouse does not move.
    ///
    /// # Arguments
    ///
    /// * `ui` - Knows how long the frame is.
    fn wait(&mut self, ui: &Ui) {
        let Some(mut active) = self.sculpting.stroke.take() else {
            return;
        };
        if active.trail.is_airbrush() && active.frame != active.first_frame {
            let seconds = ui.input(|input| input.stable_dt.min(LONG_FRAME));
            let places = active.trail.wait(seconds);
            self.touch_all(&mut active, &places);
            ui.ctx().request_repaint();
        }
        self.sculpting.stroke = Some(active);
    }

    /// Touches the surface at several places of the screen. What is beside the surface is left out.
    ///
    /// # Arguments
    ///
    /// * `active` - The stroke.
    /// * `touches` - The places.
    fn touch_all(&mut self, active: &mut Active, touches: &[Touch]) {
        for Touch { place, pressure } in touches {
            if let Some(cursor) = self.below(active, Pos2::new(place.x, place.y)) {
                self.touch(active, &cursor, *pressure);
            }
        }
    }

    /// Where a brush that follows the surface or its own way is. `None` if it is beside the surface.
    ///
    /// # Arguments
    ///
    /// * `active` - The stroke.
    /// * `place` - Where it is on the screen.
    fn below(&mut self, active: &Active, place: Pos2) -> Option<Cursor> {
        if active.reach == Reach::Below {
            return self.cursor(place, &active.size);
        }
        let start = active.start;
        let center = self.ctx.projection.level_with(place, start.center)?;
        Some(Cursor { center, ..start })
    }

    /// Takes along what the brush touched first, at the same distance from the eye. Only the last place of a frame
    /// counts. Cloth depends on all of those before it too, so they are kept for it.
    ///
    /// # Arguments
    ///
    /// * `active` - The stroke.
    fn drag(&mut self, active: &mut Active) {
        let start = active.start;
        let places = [active.pressed, active.last];
        let places = places.map(|place| self.ctx.projection.level_with(place, start.center));
        let [Some(from), Some(center)] = places else {
            return;
        };
        if active.action.points.is_empty() {
            self.touch(
                active,
                &Cursor {
                    center: from,
                    ..start
                },
                active.pressure,
            );
        }
        active.action.turn = active.turn;
        if active.action.cloth.is_none() {
            active.action.go_back(1);
        }
        self.touch(active, &Cursor { center, ..start }, active.pressure);
    }

    /// Takes back what the stroke did, and touches the surface once: where the mouse is now, or where the button went
    /// down with a size that goes to the mouse.
    ///
    /// # Arguments
    ///
    /// * `active` - The stroke.
    fn touch_again(&mut self, active: &mut Active) {
        if let Some(clay) = self.sculptor.clay() {
            active
                .changed
                .extend(active.stroke.take_back(&mut clay.surface));
        }
        active.action.go_back(0);
        let cursor = match active.method {
            Method::Anchored => self.anchored(active),
            _ => self.cursor(active.last, &active.size),
        };
        if let Some(cursor) = cursor {
            self.touch(active, &cursor, active.pressure);
        }
    }

    /// A brush that stays where the button went down, and goes to the mouse.
    ///
    /// # Arguments
    ///
    /// * `active` - The stroke.
    fn anchored(&self, active: &Active) -> Option<Cursor> {
        let start = active.start;
        let point = self.ctx.projection.length_at(start.center)?;
        let radius = active.pressed.distance(active.last) * point;
        (radius > 0.0).then_some(Cursor { radius, ..start })
    }

    /// Touches the surface.
    ///
    /// # Arguments
    ///
    /// * `active` - The stroke.
    /// * `cursor` - Where the brush is in the world.
    /// * `pressure` - How hard the user pushes the pen.
    fn touch(&mut self, active: &mut Active, cursor: &Cursor, pressure: f32) {
        active.action.go_to(cursor, pressure);
        if let Some(detail) = &mut active.action.detail {
            let point = self.ctx.projection.length_at(cursor.center);
            let longest = self
                .settings
                .detail
                .longest(cursor.radius, point.unwrap_or(cursor.radius));
            detail.longest.push(longest);
        }
        let index = active.action.points.len() - 1;
        let space = &self.target.space;
        let detail = active.action.detail_at(index, space);
        if let Some(clay) = self.sculptor.clay() {
            let place = space.dab(active.action.dab(index));
            let changed = clay.touch(&mut active.stroke, place, detail);
            active.changed.extend(changed);
        }
    }

    /// Draws what the stroke did, without a way to undo it yet.
    fn show(&mut self) {
        if let Some(mut active) = self.sculpting.stroke.take_if(|active| active.is_late) {
            active.is_late = false;
            match active.reach {
                Reach::Start => self.drag(&mut active),
                Reach::Below | Reach::Along => self.touch_again(&mut active),
            }
            self.sculpting.stroke = Some(active);
        }
        let stroke = self.sculpting.stroke.as_mut();
        let Some((active, clay)) = stroke.zip(self.sculptor.clay()) else {
            return;
        };
        if let Some(drawn) = clay.redraw_fine() {
            self.ctx.commands.preview(drawn);
        } else if !active.changed.is_empty() {
            let changed = std::mem::take(&mut active.changed);
            let moved = clay.moved(changed, SculptLook::Moving);
            self.ctx.commands.preview(moved);
        }
    }

    /// Ends the stroke, if there is one.
    fn end_stroke(&mut self) {
        if let Some(mut active) = self.sculpting.stroke.take() {
            let places = active.trail.end(on_screen(active.last));
            self.touch_all(&mut active, &places);
            let last = active.action.points.len().saturating_sub(1);
            let detail = active.action.detail_at(last, &self.target.space);
            if let Some(clay) = self.sculptor.clay() {
                active.changed.extend(clay.end(&mut active.stroke, detail));
            }
            self.sculpting.stroke = Some(active);
        }
        self.show();
        self.sculpting.waiting = None;
        let Some(active) = self.sculpting.stroke.take() else {
            return;
        };
        if let Some((before, after)) = self.sculptor.keep() {
            let sculpted = Sculpted {
                action: active.action.clone(),
                before,
                after,
            };
            sculpted.give(self.ctx.session);
            self.ctx.commands.act_late(&active.action);
        }
        self.show_kept();
    }

    /// Shows what the user made as a mesh that is not going to move, once a change is over.
    pub fn show_kept(&mut self) {
        let clay = self.sculptor.clay().filter(|clay| !clay.is_fine());
        let shown = clay.map(|clay| {
            let look = SculptLook::Mesh(clay.sculpture.clone());
            clay.moved(SculptChange::default(), look)
        });
        self.ctx.commands.preview(shown.unwrap_or_default());
    }

    /// Does what a key that was just pressed asks for.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the keyboard.
    /// * `kind` - The current brush.
    /// * `pointer` - Where the mouse is.
    fn keys(&mut self, ui: &Ui, kind: &SculptBrushKind, pointer: Pos2) {
        if let Some(value) = Adjusted::asked(ui) {
            let size = self.settings.size(kind);
            let limits = match value {
                Adjusted::Radius if size.is_in_scene => [f32::MIN_POSITIVE, f32::MAX],
                _ => value.limits(),
            };
            let old = match value {
                Adjusted::Radius => self.radius_at(pointer, &size),
                Adjusted::Strength => self.settings.of(kind).strength,
            };
            self.settings.adjusting = Some(Adjusting {
                value,
                start: pointer,
                old,
                limits,
            });
        }
        self.settings.size_mut(kind).grow(resizing(ui));
        self.color_keys(ui, pointer);
        self.run_shortcuts(ui, Some(pointer));
    }

    /// Does the commands whose shortcuts were just pressed.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the keyboard.
    /// * `pointer` - Where the mouse is, if the surface is ready. Otherwise the last face that it was on counts.
    pub fn run_shortcuts(&mut self, ui: &Ui, pointer: Option<Pos2>) {
        for command in sculpt_commands(self.ctx.extensions) {
            let shortcut = command.shortcut;
            if !shortcut.is_some_and(|shortcut| starts(ui, shortcut)) {
                continue;
            }
            let cursor = pointer.and_then(|place| self.cursor(place, &BrushSize::default()));
            let last = self.sculptor.pointed(self.target.object);
            let face = cursor.map(|cursor| cursor.face).or(last);
            let change = ChangeSculpture::asked(ui, &command, face, self.settings);
            self.ctx.commands.act_late(&change);
        }
        if let Some(place) = pointer {
            self.run_spreads(ui, place);
        }
        self.run_remakes(ui);
        run_sections(ui, self.ctx, self.target.object);
    }

    /// Makes the faces again if the shortcut of what does it was just pressed.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the keyboard.
    fn run_remakes(&mut self, ui: &Ui) {
        if self.target.check_faces().is_err() {
            return;
        }
        let choices = self.ctx.session.get_or_default::<ToolChoices>();
        for shown in sculpt_remakes(self.ctx.extensions) {
            let is_asked = shown.shortcut.is_some_and(|shortcut| starts(ui, shortcut));
            let remake =
                is_asked.then(|| Remake::new(shown, self.ctx.world, self.ctx.extensions, choices));
            if let Some(remake) = remake.flatten() {
                self.ctx.commands.act_late(&remake.action());
            }
        }
    }

    /// Shows the brush under the mouse, laid on the surface if there is one.
    ///
    /// # Arguments
    ///
    /// * `ui` - What draws it.
    /// * `kind` - The current brush.
    /// * `pointer` - Where the mouse is.
    fn draw_brush(&mut self, ui: &Ui, kind: &SculptBrushKind, pointer: Pos2) {
        let strength = self.settings.of(kind).strength;
        let mut size = self.settings.size(kind);
        let (mut place, mut line) = (pointer, None);
        let mut is_on_surface = true;
        if let Some(active) = &self.sculpting.stroke {
            is_on_surface = active.reach == Reach::Below;
            let brush = active.trail.brush().map(|it| Pos2::new(it.x, it.y));
            line = brush.filter(|brush| *brush != pointer);
            place = brush.filter(|_| !active.trail.is_line()).unwrap_or(pointer);
            size = active.size;
        }
        let cursor = match &self.sculpting.stroke {
            Some(active) if active.method == Method::Anchored => self.anchored(active),
            _ => is_on_surface.then(|| self.cursor(place, &size)).flatten(),
        };
        let painter = ui.painter_at(self.ctx.view.rect);
        if let Some(start) = line {
            let color = Color32::from_white_alpha(160);
            painter.line_segment([start, pointer], Stroke::new(1.0, color));
        }
        match cursor {
            Some(cursor) => {
                self.sculptor.point(cursor.face);
                let others = self.others(&cursor);
                draw_others(&painter, self.ctx.projection, &others);
                draw(&painter, self.ctx.projection, &cursor, strength);
            }
            None => {
                let radius = self.radius_at(place, &size);
                draw_circles(&painter, place, radius, strength);
            }
        }
    }
}

/// The same place for what does not know the window.
///
/// # Arguments
///
/// * `place` - The place.
fn on_screen(place: Pos2) -> Vec2 {
    Vec2::new(place.x, place.y)
}

/// How far the mouse turned around a place, in radians, counterclockwise. Close to the place it does not count, as the
/// smallest move would turn a lot.
///
/// # Arguments
///
/// * `center` - The place.
/// * `ends` - Where the mouse was, then where it is.
fn turn_between(center: Pos2, ends: [Pos2; 2]) -> f32 {
    /// In points.
    const CLOSE: f32 = 4.0;
    let [from, to] = ends.map(|end| end - center);
    let is_far = from.length().min(to.length()) > CLOSE;
    let turn = -Vec2::new(from.x, from.y).angle_to(Vec2::new(to.x, to.y));
    if is_far { turn } else { 0.0 }
}

/// Does what the keys of the sections of the panel are for, even while the mesh is being prepared.
///
/// # Arguments
///
/// * `ui` - What has the keyboard.
/// * `ctx` - The scene, that gets the changes.
/// * `object` - The object that the user sculpts.
pub fn run_sections(ui: &Ui, ctx: &mut ToolContext, object: Entity) {
    for section in ctx.extensions.get::<SculptSections>() {
        section.call(|section| {
            let keys = section.keys();
            for key in &keys {
                ctx.commands.hold_shortcut(key.shortcut);
            }
            let pressed = keys.iter().position(|key| starts(ui, key.shortcut));
            let asked = pressed.and_then(|index| section.press(index, ctx.world, object));
            if let Some(request) = asked {
                ctx.commands.request(ActionRequest {
                    is_late: true,
                    ..request
                });
            }
        });
    }
}

/// Whether the user just pressed a shortcut, and does not only hold it.
///
/// # Arguments
///
/// * `ui` - What has the keyboard.
/// * `shortcut` - The keys.
pub fn starts(ui: &Ui, shortcut: KeyboardShortcut) -> bool {
    let is_first = |event: &Event| match event {
        Event::Key { key, repeat, .. } => *key == shortcut.logical_key && !repeat,
        _ => false,
    };
    is_pressed(ui, shortcut.modifiers, shortcut.logical_key)
        && ui.input(|input| input.events.iter().any(is_first))
}
