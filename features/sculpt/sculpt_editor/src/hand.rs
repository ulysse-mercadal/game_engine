use crate::actions::Sculpt;
use crate::cursor::{Cursor, draw};
use crate::sculptor::Sculptor;
use crate::settings::SculptSettings;
use crate::target::Target;
use editor_api::egui::{Key, Modifiers, Pos2, Ui};
use editor_api::ui_kit::is_pressed_on;
use engine_api::ecs::Resource;
use glam::{Vec2, Vec3};
use modeling_types::{SculptLook, SculptObject};
use paint_editor_types::{Adjusted, Adjusting, Move, by_press, draw_circles, moves, resized};
use paint_types::BrushPath;
use scene_editor_types::ToolContext;
use sculpt_editor_types::{SculptBrushKind, sculpt_brushes};
use sculpt_types::{Reach, SculptStroke};
use std::sync::Arc;

/// How far the eye is without perspective, for each place of the surface to be seen the same way.
const FAR: f32 = 1e4;

/// What the user is doing. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "sculpt.sculpting")]
pub struct Sculpting {
    stroke: Option<Active>,
    /// The keys that were held when the button went down beside the surface. The stroke starts where the mouse meets
    /// it.
    waiting: Option<Modifiers>,
    /// The button that is down is for the brush.
    is_held: bool,
}

/// A stroke that goes on.
struct Active {
    stroke: SculptStroke,
    reach: Reach,
    /// What makes the same stroke, until now.
    action: Sculpt,
    trail: BrushPath,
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
    /// Between two times that it touches the surface, in points.
    step: f32,
    /// The vertices that changed since the last frame.
    changed: Vec<u32>,
    frame: u64,
}

impl Sculpting {
    /// Whether the user is sculpting now.
    pub fn has_stroke(&self) -> bool {
        self.stroke.is_some()
    }

    /// Forgets a stroke that cannot go on, such as when nothing is selected anymore. Returns whether there was one.
    pub fn give_up(&mut self) -> bool {
        self.is_held = false;
        self.waiting = None;
        self.stroke.take().is_some()
    }
}

/// Everything that the brush needs for a frame.
pub struct Hand<'a, 'b> {
    /// Without what follows, that comes from its session.
    pub ctx: &'a mut ToolContext<'b>,
    pub settings: &'a mut SculptSettings,
    pub sculpting: &'a mut Sculpting,
    pub sculptor: &'a mut Sculptor,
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
        if self.sculpting.stroke.is_none() && !self.follow_mesh() {
            self.sculpting.waiting = None;
            ui.ctx().request_repaint();
            return std::mem::take(&mut self.sculpting.is_held);
        }
        let Some(kind) = self.settings.kind(self.ctx.extensions) else {
            return false;
        };
        if self.adjust(ui, &kind) {
            return true;
        }
        let was_held = self.sculpting.is_held;
        self.follow(ui);
        let is_down = ui.input(|input| input.pointer.primary_down());
        if !is_down {
            self.end_stroke();
        }
        self.show();
        let is_taken = was_held || self.sculpting.is_held;
        self.sculpting.is_held &= is_down;
        if let Some(pointer) = self.ctx.view.hover_pos() {
            self.keys(ui, &kind, pointer);
            self.draw_brush(ui, &kind, pointer);
        }
        is_taken
    }

    /// Makes the surface the one of the object. Returns whether it is ready.
    fn follow_mesh(&mut self) -> bool {
        let (is_ready, moved) = self.sculptor.follow(self.ctx.world, self.target);
        if let Some(moved) = moved {
            self.ctx.commands.preview(moved);
        }
        is_ready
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
        *self.settings.adjusted(adjusting.value, kind) = new.value;
        if new.is_over {
            self.settings.adjusting = None;
            self.sculpting.is_held = true;
        }
        self.ctx.commands.hold_shortcuts();
        let strength = self.settings.of(kind).strength;
        let painter = ui.painter_at(self.ctx.view.rect);
        draw_circles(&painter, adjusting.start, self.settings.radius, strength);
        true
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
        let clay = clay.filter(|clay| Arc::ptr_eq(&clay.mesh, &self.target.mesh));
        let Some(clay) = clay.filter(|_| is_next) else {
            self.sculpting.give_up();
            let unknown = self.sculptor.start_again();
            return self.ctx.commands.preview(unknown);
        };
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            self.ctx.commands.preview(clay.take_back());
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
        let is_ours = |part: &Vec<Move>| match part.first() {
            Some(Move::Press(place, _)) => is_pressed_on(ui, self.ctx.view, *place),
            _ => true,
        };
        let parts = by_press(moves(ui)).into_iter().filter(is_ours);
        for step in parts.collect::<Vec<_>>().into_iter().flatten() {
            if let Move::Press(_, modifiers) = step {
                self.end_stroke();
                self.sculpting.waiting = Some(modifiers).filter(|it| !it.alt);
            }
            if let Some(modifiers) = self.sculpting.waiting {
                self.start(ui, step.place(), modifiers);
            }
            self.go_to(step.place());
            if matches!(step, Move::Release(_)) {
                self.end_stroke();
            }
        }
    }

    /// Starts a stroke if the surface is there. With Shift, the brush is the one that smooths, and with Ctrl it does
    /// the opposite.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `place` - Where the mouse is.
    /// * `modifiers` - The keys that were held.
    fn start(&mut self, ui: &Ui, place: Pos2, modifiers: Modifiers) {
        let kind = self.held_kind(modifiers.shift);
        let hit = self.cursor(place);
        let Some((kind, cursor)) = kind.zip(hit) else {
            return;
        };
        let mut settings = self.settings.of(&kind);
        settings.is_inverted ^= modifiers.command;
        let symmetry = self.settings.symmetry;
        let extensions = self.ctx.extensions;
        let brush = settings.held(&kind, extensions, &self.target.space, symmetry);
        let mut action = Sculpt::new(self.target.object, &kind, &settings, symmetry);
        let falloff = settings.falloff(extensions);
        action.falloff = falloff.map(|shape| shape.id.to_owned());
        action.eye = Some(self.ctx.projection.eye_place().unwrap_or_else(|| {
            let ray = self.ctx.projection.ray(place);
            cursor.center - ray.direction * FAR
        }));
        self.sculpting.is_held = true;
        self.sculpting.waiting = None;
        self.sculpting.stroke = Some(Active {
            stroke: SculptStroke::new(brush),
            reach: kind.reach,
            action,
            trail: BrushPath::default(),
            start: cursor,
            pressed: place,
            last: place,
            turn: 0.0,
            is_late: false,
            step: self.settings.radius * 2.0 * settings.spacing,
            changed: Vec::new(),
            frame: ui.ctx().cumulative_frame_nr(),
        });
    }

    /// The current brush, or the one that comes with Shift.
    ///
    /// # Arguments
    ///
    /// * `is_quick` - Whether Shift is held.
    fn held_kind(&self, is_quick: bool) -> Option<SculptBrushKind> {
        let mut all = sculpt_brushes(self.ctx.extensions).into_iter();
        let quick = is_quick.then(|| all.find(|kind| kind.is_quick)).flatten();
        quick.or_else(|| self.settings.kind(self.ctx.extensions))
    }

    /// The surface at a place of the screen. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    fn cursor(&mut self, place: Pos2) -> Option<Cursor> {
        let surface = &self.sculptor.clay()?.surface;
        let space = &self.target.space;
        Cursor::find(
            surface,
            space,
            self.ctx.projection,
            place,
            self.settings.radius,
        )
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
        match active.reach {
            Reach::Start => {
                active.turn += turn_between(active.pressed, [active.last, place]);
                active.last = place;
                active.is_late = true;
            }
            Reach::Below | Reach::Along => {
                for mark in active.trail.go_to(Vec2::new(place.x, place.y), active.step) {
                    let place = Pos2::new(mark.center.x, mark.center.y);
                    if let Some((center, radius)) = self.below(&active, place) {
                        self.touch(&mut active, center, radius);
                    }
                }
            }
        }
        self.sculpting.stroke = Some(active);
    }

    /// Where a brush that follows the surface or its own way is, then its size there. `None` if it is beside the
    /// surface.
    ///
    /// # Arguments
    ///
    /// * `active` - The stroke.
    /// * `place` - Where it is on the screen.
    fn below(&mut self, active: &Active, place: Pos2) -> Option<(Vec3, f32)> {
        if active.reach == Reach::Below {
            let cursor = self.cursor(place)?;
            return Some((cursor.center, cursor.radius));
        }
        let start = active.start;
        let center = self.ctx.projection.level_with(place, start.center)?;
        Some((center, start.radius))
    }

    /// Takes along what the brush touched first, at the same distance from the eye. Only the last place of a frame
    /// counts.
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
            self.touch(active, from, start.radius);
        }
        active.action.turn = active.turn;
        active.action.points.truncate(1);
        active.action.radii.truncate(1);
        self.touch(active, center, start.radius);
    }

    /// Touches the surface.
    ///
    /// # Arguments
    ///
    /// * `active` - The stroke.
    /// * `center` - Where the brush is in the world.
    /// * `radius` - Its size there.
    fn touch(&mut self, active: &mut Active, center: Vec3, radius: f32) {
        active.action.points.push(center);
        active.action.radii.push(radius);
        let place = active.action.dab(active.action.points.len() - 1);
        if let Some(clay) = self.sculptor.clay() {
            let place = self.target.space.dab(place);
            let changed = active.stroke.touch(&mut clay.surface, place);
            active.changed.extend(changed);
        }
    }

    /// Draws what the stroke did, without a way to undo it yet.
    fn show(&mut self) {
        if let Some(mut active) = self.sculpting.stroke.take_if(|active| active.is_late) {
            active.is_late = false;
            self.drag(&mut active);
            self.sculpting.stroke = Some(active);
        }
        let stroke = self.sculpting.stroke.as_mut();
        let Some((active, clay)) = stroke.zip(self.sculptor.clay()) else {
            return;
        };
        if !active.changed.is_empty() {
            let changed = std::mem::take(&mut active.changed);
            let moved = clay.moved(&changed, SculptLook::Moving);
            self.ctx.commands.preview(moved);
        }
    }

    /// Ends the stroke, if there is one.
    fn end_stroke(&mut self) {
        self.show();
        self.sculpting.waiting = None;
        let Some(active) = self.sculpting.stroke.take() else {
            return;
        };
        if let Some(sculpted) = self.sculptor.keep(&active.action) {
            sculpted.give(self.ctx.session);
            self.ctx.commands.act(&active.action);
        }
        if let Some(clay) = self.sculptor.clay() {
            let look = SculptLook::Mesh(clay.mesh.clone());
            self.ctx.commands.preview(clay.moved(&[], look));
        }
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
            self.settings.adjusting = Some(Adjusting {
                value,
                start: pointer,
                old: *self.settings.adjusted(value, kind),
            });
        }
        self.settings.radius = resized(ui, self.settings.radius);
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
        let cursor = match &self.sculpting.stroke {
            Some(active) if active.reach != Reach::Below => None,
            _ => self.cursor(pointer),
        };
        let painter = ui.painter_at(self.ctx.view.rect);
        match cursor {
            Some(cursor) => draw(&painter, self.ctx.projection, &cursor, strength),
            None => draw_circles(&painter, pointer, self.settings.radius, strength),
        }
    }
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
