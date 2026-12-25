//! What the mouse and the keyboard do with a brush, in the view as on the image.

use crate::moves::{Move, from_press, has_release, is_drag, moves};
use crate::settings::{Adjusted, Adjusting, Held, PaintSettings, RADIUS, Source};
use crate::surface::Surfaces;
use crate::target::Target;
use editor_api::egui::{Color32, CursorIcon, Key, Modifiers, Pos2, Response, Stroke as Line, Ui};
use editor_api::ui_kit::tr;
use editor_api::{Commands, WorldView};
use engine_api::ecs::Resource;
use engine_api::{Assets, Extensions};
use glam::{Vec2, Vec4};
use material_types::ReplacePixels;
use paint_editor_types::{Reach, brushes};
use paint_types::{Brush, Canvas, Pixels, Stroke};
use scene_types::Image;

/// What the user is doing. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "paint.painting")]
pub struct Painting {
    stroke: Option<Active>,
    pub surfaces: Surfaces,
    /// The button that is down is for the brush.
    is_held: bool,
    waiting: Option<Waiting>,
}

/// Moves that a later frame will use: a stroke that starts in the frame where another one ends,
/// or a press on another object until the mouse goes away from there.
struct Waiting {
    place: Place,
    moves: Vec<Move>,
    /// They would select another object if they were a click.
    may_select: bool,
}

/// A stroke that goes on.
struct Active {
    image: String,
    /// Id of the brush. Another one could come with Shift meanwhile.
    brush: &'static str,
    stroke: Stroke,
    place: Place,
    /// See [`Assets::origin`].
    origin: u64,
    /// How many times the image was changed, once what was asked for is done.
    edits: u64,
    /// From the brush to what it copies.
    source: Option<Vec2>,
    is_inverted: bool,
    frame: u64,
}

/// Where the user paints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    View,
    Image,
}

/// Everything that a brush needs for a frame.
pub struct Hand<'a> {
    pub place: Place,
    pub world: WorldView<'a>,
    pub commands: &'a mut Commands,
    pub extensions: &'a Extensions,
    pub settings: &'a mut PaintSettings,
    pub painting: &'a mut Painting,
    pub target: &'a Target,
    /// What shows the image.
    pub response: &'a Response,
}

/// What shows the image during a frame. It is only built when the brush needs it.
pub trait Shown {
    fn canvases<'a>(
        &self,
        surfaces: &'a mut Surfaces,
        settings: &PaintSettings,
    ) -> Vec<&'a dyn Canvas>;

    /// The source for a place of the screen.
    fn source_at(
        &self,
        surfaces: &mut Surfaces,
        settings: &PaintSettings,
        place: Vec2,
    ) -> Option<Source>;

    /// Where a source is on the screen, if it is there.
    fn place_of(&self, source: &Source) -> Option<Vec2>;
}

pub fn to_vec(place: Pos2) -> Vec2 {
    Vec2::new(place.x, place.y)
}

/// Whether the user just pressed a key with exactly these modifiers, not while writing.
fn is_pressed(ui: &Ui, modifiers: Modifiers, key: Key) -> bool {
    let is_busy = ui.ctx().text_edit_focused() || ui.memory(|it| it.top_modal_layer().is_some());
    !is_busy
        && ui.input(|input| {
            let is_exact = input.modifiers.matches_exact(modifiers);
            input.key_pressed(key) && is_exact && !input.pointer.any_down()
        })
}

impl Hand<'_> {
    /// Returns whether the mouse is for the brush. `is_free` tells that a click would not select
    /// something else.
    pub fn work(&mut self, ui: &Ui, shown: &impl Shown, is_free: bool) -> bool {
        if self.adjust(ui) {
            return true;
        }
        let waiting = self.painting.waiting.take_if(|it| it.place == self.place);
        let is_free = is_free && !waiting.as_ref().is_some_and(|it| it.may_select);
        let moves = self.moves(ui, waiting);
        if self.has_stroke() {
            self.go_on(ui, shown, moves);
            return true;
        }
        let is_down = ui.input(|input| input.pointer.primary_down());
        // The frame where the button goes up is still for the brush.
        let was_held = self.painting.is_held;
        self.painting.is_held = was_held && is_down;
        let is_taken = self.press(ui, shown, moves, is_free) || was_held;
        let pointer = self.response.hover_pos();
        if let Some(pointer) = pointer.filter(|_| is_taken || is_free) {
            self.keys(ui, shown, pointer);
            self.draw_brush(ui, pointer);
        }
        is_taken
    }

    fn has_stroke(&self) -> bool {
        let stroke = self.painting.stroke.as_ref();
        stroke.is_some_and(|stroke| stroke.place == self.place)
    }

    /// Those of this frame, after those that wait.
    fn moves(&self, ui: &Ui, waiting: Option<Waiting>) -> Vec<Move> {
        let new = moves(ui);
        if waiting.is_none() && !self.has_stroke() && !self.is_ours(ui, &new) {
            return Vec::new();
        }
        let mut all = waiting.map_or_else(Vec::new, |it| it.moves);
        all.extend(new);
        all
    }

    /// Whether the button went down on what shows the image, and nothing over it.
    fn is_ours(&self, ui: &Ui, moves: &[Move]) -> bool {
        if self.response.is_pointer_button_down_on() || self.response.clicked() {
            return true;
        }
        // The response does not tell about a drag that is over within a frame.
        let moves = from_press(moves.to_vec());
        let start = moves.first().map(Move::place).filter(|_| is_drag(&moves));
        start.is_some_and(|start| {
            let layer = ui.ctx().layer_id_at(start);
            self.response.rect.contains(start) && layer == Some(self.response.layer_id)
        })
    }

    /// Keeps what starts with a press for the next frame.
    fn wait(&mut self, ui: &Ui, moves: Vec<Move>, may_select: bool) {
        let moves = from_press(moves);
        if !moves.is_empty() {
            let place = self.place;
            self.painting.waiting = Some(Waiting {
                place,
                moves,
                may_select,
            });
            ui.ctx().request_repaint();
        }
    }

    /// Starts a stroke if the button went down. Returns whether it was for the brush.
    fn press(&mut self, ui: &Ui, shown: &impl Shown, moves: Vec<Move>, is_free: bool) -> bool {
        let moves = from_press(moves);
        let Some(Move::Press(place, modifiers)) = moves.first().copied() else {
            return false;
        };
        // Alt is for turning around the object. The button may also have gone up while the view was
        // hidden.
        let is_lost = !has_release(&moves) && !ui.input(|input| input.pointer.primary_down());
        if modifiers.alt || is_lost {
            return false;
        }
        if !is_free && !is_drag(&moves) {
            // A click selects what is there, but a stroke may start there.
            if !has_release(&moves) {
                self.wait(ui, moves, true);
            }
            return false;
        }
        self.painting.is_held = !has_release(&moves);
        self.start_stroke(ui, shown, to_vec(place), modifiers, moves[1..].to_vec());
        true
    }

    fn keys(&mut self, ui: &Ui, shown: &impl Shown, pointer: Pos2) {
        let plain = Modifiers::NONE;
        let kind = self.settings.kind(self.extensions);
        for (modifiers, value) in [
            (plain, Adjusted::Radius),
            (Modifiers::SHIFT, Adjusted::Strength),
        ] {
            if let Some(kind) = kind.filter(|_| is_pressed(ui, modifiers, Key::F)) {
                self.settings.adjusting = Some(Adjusting {
                    value,
                    start: pointer,
                    old: match value {
                        Adjusted::Radius => self.settings.radius,
                        Adjusted::Strength => self.settings.values(&kind).strength,
                    },
                });
            }
        }
        for (key, factor) in [(Key::OpenBracket, 1.0 / 1.2), (Key::CloseBracket, 1.2)] {
            if is_pressed(ui, plain, key) {
                self.set_radius(self.settings.radius * factor);
            }
        }
        if is_pressed(ui, plain, Key::X) {
            self.settings.colors.reverse();
            self.settings.levels.reverse();
        }
        if is_pressed(ui, Modifiers::SHIFT, Key::X) {
            self.take_color(shown, to_vec(pointer));
        }
    }

    fn set_radius(&mut self, radius: f32) {
        self.settings.radius = radius.clamp(*RADIUS.start(), *RADIUS.end());
    }

    /// The mouse changes the size or the strength of the brush, until a click.
    fn adjust(&mut self, ui: &Ui) -> bool {
        let Some(adjusting) = self.settings.adjusting else {
            return false;
        };
        // The other panel started it.
        if !self.response.rect.contains(adjusting.start) {
            return false;
        }
        let (pointer, is_done, is_canceled) = ui.input(|input| {
            (
                input.pointer.latest_pos().unwrap_or(adjusting.start),
                input.pointer.primary_pressed() || input.key_pressed(Key::Enter),
                input.key_pressed(Key::Escape) || input.pointer.secondary_pressed(),
            )
        });
        let moved = pointer.x - adjusting.start.x;
        let moved = if is_canceled { 0.0 } else { moved };
        match adjusting.value {
            Adjusted::Radius => self.set_radius(adjusting.old + moved),
            Adjusted::Strength => {
                if let Some(kind) = self.settings.kind(self.extensions) {
                    let strength = adjusting.old + moved / 200.0;
                    self.settings.values_mut(&kind).strength = strength.clamp(0.0, 1.0);
                }
            }
        }
        if is_done || is_canceled {
            self.settings.adjusting = None;
            // The click must not paint.
            self.painting.is_held = true;
        }
        self.draw_brush(ui, adjusting.start);
        true
    }

    fn start_stroke(
        &mut self,
        ui: &Ui,
        shown: &impl Shown,
        place: Vec2,
        modifiers: Modifiers,
        moves: Vec<Move>,
    ) {
        let Some(held) = self.held(modifiers) else {
            return;
        };
        // The other panel was hidden before the end of its stroke.
        if let Some(old) = self.painting.stroke.take().filter(|it| self.is_current(it)) {
            return self.finish(old);
        }
        if held.kind.has_source && modifiers.command {
            let source = shown.source_at(&mut self.painting.surfaces, self.settings, place);
            self.settings.source = source;
            return;
        }
        let source = self.settings.source.as_ref();
        let source = source.and_then(|source| Some(shown.place_of(source)? - place));
        let Some(mut active) = self.start(ui, held.kind.id, source, modifiers.command) else {
            return;
        };
        let brush = self.brush(&held, &active);
        let canvases = shown.canvases(&mut self.painting.surfaces, self.settings);
        match held.kind.reach {
            Reach::Circle => {
                active.stroke.go_to(place, &brush, &canvases);
                self.follow(ui, shown, active, moves);
            }
            Reach::Area => {
                let tolerance = self.settings.tolerance;
                active.stroke.fill(place, tolerance, &brush, &canvases);
                self.finish(active);
            }
        }
    }

    /// The current brush, or the one that comes with Shift.
    fn held(&self, modifiers: Modifiers) -> Option<Held> {
        let mut kind = self.settings.kind(self.extensions)?;
        if modifiers.shift {
            let all = brushes(self.extensions);
            kind = all.into_iter().find(|kind| kind.is_quick).unwrap_or(kind);
        }
        self.settings.hold(kind, self.extensions)
    }

    fn start(
        &mut self,
        ui: &Ui,
        brush: &'static str,
        source: Option<Vec2>,
        is_inverted: bool,
    ) -> Option<Active> {
        let name = self.target.image.as_ref().ok()?;
        let seams = match self.place {
            Place::View => {
                let margin = self.settings.margin;
                let surfaces = &mut self.painting.surfaces;
                surfaces.seams(self.world, self.target, margin)
            }
            Place::Image => Default::default(),
        };
        let assets = self.world.resource::<Assets>()?;
        let image = assets.get::<Image>(name)?;
        let pixels = Pixels::new(image.size(), image.pixels().to_vec());
        Some(Active {
            image: name.clone(),
            brush,
            stroke: Stroke::new(pixels, seams),
            place: self.place,
            origin: assets.origin::<Image>(name)?,
            edits: image.edits(),
            source,
            is_inverted,
            frame: ui.ctx().cumulative_frame_nr(),
        })
    }

    fn brush(&self, held: &Held, active: &Active) -> Brush {
        let index = usize::from(active.is_inverted);
        let color = match self.target.part.is_color {
            true => self.settings.colors[index].map(|level| f32::from(level) / 255.0),
            false => [self.settings.levels[index]; 3],
        };
        Brush {
            effect: held.kind.effect,
            blend: held.blend.blend,
            falloff: held.falloff.falloff,
            color: Vec4::new(color[0], color[1], color[2], 1.0),
            radius: self.settings.radius,
            strength: held.values.strength,
            spacing: held.values.spacing,
            builds_up: held.kind.builds_up.unwrap_or(held.values.builds_up),
            channels: self.target.part.channels,
            source: active.source,
        }
    }

    /// Moves the brush, unless the stroke is over.
    fn go_on(&mut self, ui: &Ui, shown: &impl Shown, moves: Vec<Move>) {
        // If something else changed the image, the stroke does not know its pixels anymore.
        let stroke = self.painting.stroke.take();
        let Some(mut active) = stroke.filter(|active| self.is_current(active)) else {
            return;
        };
        let frame = ui.ctx().cumulative_frame_nr();
        // The view was hidden meanwhile, or shows something else.
        let is_going_on =
            active.frame + 1 >= frame && self.target.image.as_ref() == Ok(&active.image);
        if !is_going_on {
            return self.finish(active);
        }
        active.frame = frame;
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            return self.cancel(active);
        }
        self.follow(ui, shown, active, moves);
        if let Some(pointer) = ui.input(|input| input.pointer.latest_pos()) {
            self.draw_brush(ui, pointer);
        }
    }

    /// Moves the brush through each place, until the button goes up.
    fn follow(&mut self, ui: &Ui, shown: &impl Shown, mut active: Active, moves: Vec<Move>) {
        let end = moves.iter().position(|it| matches!(it, Move::Release(_)));
        let (now, later) = moves.split_at(end.map_or(moves.len(), |end| end + 1));
        let all = brushes(self.extensions);
        let kind = all.into_iter().find(|kind| kind.id == active.brush);
        let held = kind.and_then(|kind| self.settings.hold(kind, self.extensions));
        if let Some(held) = held.filter(|_| !now.is_empty()) {
            let brush = self.brush(&held, &active);
            let canvases = shown.canvases(&mut self.painting.surfaces, self.settings);
            for step in now {
                let place = to_vec(step.place());
                active.stroke.go_to(place, &brush, &canvases);
            }
        }
        self.show(&mut active);
        // The button may have gone up out of the window.
        let is_down = ui.input(|input| input.pointer.primary_down()) || !later.is_empty();
        if end.is_none() && is_down {
            self.painting.stroke = Some(active);
        } else {
            self.finish(active);
            self.wait(ui, later.to_vec(), false);
        }
    }

    fn is_current(&self, active: &Active) -> bool {
        let is_same = |assets: &Assets| {
            let image = assets.get::<Image>(&active.image);
            let edits = image.map(Image::edits);
            let origin = assets.origin::<Image>(&active.image);
            edits == Some(active.edits) && origin == Some(active.origin)
        };
        self.world
            .resource::<Assets>()
            .is_some_and(|it| is_same(&it))
    }

    /// Puts what changed in the image, without a way to undo it yet.
    fn show(&mut self, active: &mut Active) {
        let patches = active.stroke.take_changes();
        if !patches.is_empty() {
            active.edits += patches.len() as u64;
            let image = active.image.clone();
            self.commands.preview(ReplacePixels { image, patches });
        }
    }

    /// The whole stroke becomes a single change.
    fn finish(&mut self, active: Active) {
        let finished = active.stroke.finish();
        if finished.after.is_empty() {
            return;
        }
        let image = active.image;
        self.commands.preview(ReplacePixels {
            image: image.clone(),
            patches: finished.before,
        });
        let patches = finished.after;
        let change = ReplacePixels { image, patches };
        self.commands.run(tr("Paint"), change);
    }

    fn cancel(&mut self, active: Active) {
        let patches = active.stroke.finish().before;
        let image = active.image;
        self.commands.preview(ReplacePixels { image, patches });
        self.painting.is_held = true;
    }

    fn take_color(&mut self, shown: &impl Shown, place: Vec2) {
        let canvases = shown.canvases(&mut self.painting.surfaces, self.settings);
        let point = canvases.first().and_then(|canvas| canvas.at(place));
        let (Some(point), Ok(name)) = (point, &self.target.image) else {
            return;
        };
        let Some(assets) = self.world.resource::<Assets>() else {
            return;
        };
        let Some(image) = assets.get::<Image>(name) else {
            return;
        };
        let [width, height] = image.size();
        let [x, y] = point
            .as_uvec2()
            .min([width - 1, height - 1].into())
            .to_array();
        let start = (y as usize * width as usize + x as usize) * 4;
        let pixel = &image.pixels()[start..start + 4];
        self.settings.colors[0] = [pixel[0], pixel[1], pixel[2]];
        let channel = self.target.part.channels.iter().position(|it| *it);
        if let Some(channel) = channel {
            self.settings.levels[0] = f32::from(pixel[channel]) / 255.0;
        }
    }

    /// A circle for its size, and one for its strength.
    fn draw_brush(&self, ui: &Ui, center: Pos2) {
        let Some(kind) = self.settings.kind(self.extensions) else {
            return;
        };
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        if kind.reach == Reach::Area {
            return;
        }
        let painter = ui.painter_at(self.response.rect);
        let radius = self.settings.radius;
        let strength = self.settings.values(&kind).strength;
        // Seen on any color.
        let dark = Line::new(2.5, Color32::from_black_alpha(110));
        let light = Line::new(1.2, Color32::from_white_alpha(230));
        painter.circle_stroke(center, radius, dark);
        painter.circle_stroke(center, radius, light);
        if strength < 1.0 {
            let faint = Line::new(1.0, Color32::from_white_alpha(120));
            painter.circle_stroke(center, radius * strength, faint);
        }
    }
}
