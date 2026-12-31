//! What the mouse and the keyboard do with a brush, in the view as on the image.

use crate::settings::{Held, PaintSettings, Source};
use crate::surface::Surfaces;
use crate::target::Target;
use editor_api::egui::{CursorIcon, Key, Modifiers, Pos2, Response, Ui};
use editor_api::ui_kit::{is_pressed_on, tr};
use editor_api::{Commands, WorldView};
use engine_api::ecs::Resource;
use engine_api::{Assets, Extensions};
use glam::{Vec2, Vec4};
use material_types::ReplacePixels;
use paint_editor_types::{
    Adjusted, Adjusting, Move, Reach, brushes, by_press, draw_circles, from_press, has_release,
    is_drag, is_pressed, moves, resized,
};
use paint_types::{Brush, Canvas, Pixels, Seams, Stroke};
use scene_types::Image;
use std::sync::Arc;

/// What the user is doing. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "paint.painting")]
pub struct Painting {
    stroke: Option<Active>,
    pub surfaces: Surfaces,
    /// The button that is down is for the brush.
    is_held: bool,
    waiting: Option<Waiting>,
    /// The frame where the mouse last ended a change of the size or the strength of the brush.
    adjusted: Option<u64>,
}

/// Moves that the next frame will use: a stroke that starts in the frame where another one ends,
/// or a press on another object until the mouse goes away from there.
struct Waiting {
    place: Place,
    image: String,
    moves: Vec<Move>,
    frame: u64,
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
    /// Prepares what the brush paints on.
    ///
    /// # Arguments
    ///
    /// * `surfaces` - What was already computed to show the image.
    /// * `settings` - What the user chose to paint with.
    fn canvases<'a>(
        &self,
        surfaces: &'a mut Surfaces,
        settings: &PaintSettings,
    ) -> Vec<&'a dyn Canvas>;

    /// The source for a place of the screen.
    ///
    /// # Arguments
    ///
    /// * `surfaces` - What was already computed to show the image.
    /// * `settings` - What the user chose to paint with.
    /// * `place` - On the screen.
    fn source_at(
        &self,
        surfaces: &mut Surfaces,
        settings: &PaintSettings,
        place: Vec2,
    ) -> Option<Source>;

    /// Where a source is on the screen, if it is there.
    ///
    /// # Arguments
    ///
    /// * `source` - What a brush copies.
    fn place_of(&self, source: &Source) -> Option<Vec2>;

    /// Whether a click selects something else instead of painting.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the click is, on the screen.
    fn selects_at(&self, place: Pos2) -> bool;
}

/// The same place, for calculations.
///
/// # Arguments
///
/// * `place` - On the screen.
pub fn to_vec(place: Pos2) -> Vec2 {
    Vec2::new(place.x, place.y)
}

/// Prepares to paint on an image. `None` if it is not there.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `name` - The path of the image.
/// * `seams` - What follows the pixels of the model.
pub fn new_stroke(world: WorldView, name: &str, seams: Arc<Seams>) -> Option<Stroke> {
    let assets = world.resource::<Assets>()?;
    let image = assets.get::<Image>(name)?;
    let pixels = Pixels::new(image.size(), image.pixels().to_vec());
    Some(Stroke::new(pixels, seams))
}

/// A brush, as the user chose it.
///
/// # Arguments
///
/// * `settings` - What the user chose to paint with.
/// * `held` - What the user holds.
/// * `target` - What is painted.
/// * `is_inverted` - Whether it paints with the other color.
/// * `source` - From the brush to what it copies.
pub fn brush_of(
    settings: &PaintSettings,
    held: &Held,
    target: &Target,
    is_inverted: bool,
    source: Option<Vec2>,
) -> Brush {
    let index = usize::from(is_inverted);
    let color = match target.part.is_color {
        true => settings.colors[index].map(|level| f32::from(level) / 255.0),
        false => [settings.levels[index]; 3],
    };
    Brush {
        effect: held.kind.effect,
        blend: held.blend.blend,
        falloff: held.falloff.falloff,
        color: Vec4::new(color[0], color[1], color[2], 1.0),
        radius: settings.radius,
        strength: held.values.strength,
        spacing: held.values.spacing,
        builds_up: held.kind.builds_up.unwrap_or(held.values.builds_up),
        channels: target.part.channels,
        source,
    }
}

impl Hand<'_> {
    /// Does what the mouse and the keyboard ask for. Returns whether the mouse is for the brush.
    /// The frame where the button goes up is still for the brush.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `shown` - What is under the mouse.
    /// * `is_free` - Whether a click would not select something else.
    pub fn work(&mut self, ui: &Ui, shown: &impl Shown, is_free: bool) -> bool {
        if self.adjust(ui) {
            return true;
        }
        let waiting = self.take_waiting(ui);
        let is_free = is_free && waiting.is_empty();
        let (moves, is_click_elsewhere) = self.moves(ui, shown, waiting);
        if self.has_stroke() {
            self.go_on(ui, shown, moves);
            return !is_click_elsewhere;
        }
        let is_down = ui.input(|input| input.pointer.primary_down());
        let was_held = self.painting.is_held;
        self.painting.is_held = was_held && is_down;
        let is_taken = self.press(ui, shown, moves) || was_held;
        let pointer = self.response.hover_pos();
        if let Some(pointer) = pointer.filter(|_| is_taken || is_free) {
            self.keys(ui, shown, pointer);
            self.draw_brush(ui, pointer);
        }
        is_taken && !is_click_elsewhere
    }

    fn has_stroke(&self) -> bool {
        let stroke = self.painting.stroke.as_ref();
        stroke.is_some_and(|stroke| stroke.place == self.place)
    }

    /// What the last frame left for this one, if the same image is still there.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the image is shown.
    fn take_waiting(&mut self, ui: &Ui) -> Vec<Move> {
        let waiting = self.painting.waiting.take_if(|it| it.place == self.place);
        let is_current = |it: &Waiting| {
            let is_recent = it.frame + 1 >= ui.ctx().cumulative_frame_nr();
            is_recent && self.target.image.as_ref() == Ok(&it.image)
        };
        waiting
            .filter(is_current)
            .map_or_else(Vec::new, |it| it.moves)
    }

    /// The moves of this frame that are for the brush, after those that wait. Also returns whether
    /// the last thing that the user did was a click to select something else.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the image is shown.
    /// * `shown` - What is under the mouse.
    /// * `waiting` - What the last frame left.
    fn moves(&self, ui: &Ui, shown: &impl Shown, waiting: Vec<Move>) -> (Vec<Move>, bool) {
        let mut all = waiting;
        let mut is_click_elsewhere = false;
        let mut is_for_brush = !all.is_empty() || self.has_stroke();
        for part in by_press(moves(ui)) {
            if let Some(Move::Press(place, _)) = part.first().copied() {
                let is_click = has_release(&part) && !is_drag(&part);
                is_click_elsewhere = is_click && shown.selects_at(place);
                is_for_brush = !is_click_elsewhere && is_pressed_on(ui, self.response, place);
            }
            if is_for_brush {
                all.extend(part);
            }
        }
        (all, is_click_elsewhere)
    }

    /// Keeps what starts with a press for the next frame.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the image is shown.
    /// * `moves` - What the user did, all of it for the brush.
    fn wait(&mut self, ui: &Ui, moves: Vec<Move>) {
        let moves = from_press(moves);
        let Some(image) = self
            .target
            .image
            .as_ref()
            .ok()
            .filter(|_| !moves.is_empty())
        else {
            return;
        };
        self.painting.waiting = Some(Waiting {
            place: self.place,
            image: image.clone(),
            moves,
            frame: ui.ctx().cumulative_frame_nr(),
        });
        ui.ctx().request_repaint();
    }

    /// Starts a stroke if the button went down. Returns whether it was for the brush. A click on
    /// something else selects it, but a stroke may start there. Alt is for turning around the
    /// object. The button may also have gone up while the view was hidden.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the image is shown.
    /// * `shown` - What is under the mouse.
    /// * `moves` - What the user did.
    fn press(&mut self, ui: &Ui, shown: &impl Shown, moves: Vec<Move>) -> bool {
        let moves = from_press(moves);
        let Some(Move::Press(place, modifiers)) = moves.first().copied() else {
            return false;
        };
        let is_lost = !has_release(&moves) && !ui.input(|input| input.pointer.primary_down());
        if modifiers.alt || is_lost {
            return false;
        }
        if !is_drag(&moves) && shown.selects_at(place) {
            if has_release(&moves) {
                return self.press(ui, shown, moves[1..].to_vec());
            }
            self.wait(ui, moves);
            return false;
        }
        self.painting.is_held = !has_release(&moves);
        self.start_stroke(ui, shown, to_vec(place), modifiers, moves[1..].to_vec());
        true
    }

    /// Does what a key that was just pressed asks for.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `shown` - What is under the mouse.
    /// * `pointer` - Where the mouse is, on the screen.
    fn keys(&mut self, ui: &Ui, shown: &impl Shown, pointer: Pos2) {
        let kind = self.settings.kind(self.extensions);
        if let Some((kind, value)) = kind.zip(Adjusted::asked(ui)) {
            self.settings.adjusting = Some(Adjusting {
                value,
                limits: value.limits(),
                start: pointer,
                old: match value {
                    Adjusted::Radius => self.settings.radius,
                    Adjusted::Strength => self.settings.values(&kind).strength,
                },
            });
        }
        self.settings.radius = resized(ui, self.settings.radius);
        if is_pressed(ui, Modifiers::NONE, Key::X) {
            self.settings.colors.reverse();
            self.settings.levels.reverse();
        }
        if is_pressed(ui, Modifiers::SHIFT, Key::X) {
            self.take_color(shown, to_vec(pointer));
        }
    }

    /// The mouse changes the size or the strength of the brush, until a click. Returns whether it
    /// does. The other panel may have started it, which shows the brush then. That click does not
    /// paint, in any of them.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    fn adjust(&mut self, ui: &Ui) -> bool {
        let frame = ui.ctx().cumulative_frame_nr();
        let Some(adjusting) = self.settings.adjusting else {
            return self.painting.adjusted == Some(frame);
        };
        let adjusted = adjusting.follow(ui);
        match adjusting.value {
            Adjusted::Radius => self.settings.radius = adjusted.value,
            Adjusted::Strength => {
                if let Some(kind) = self.settings.kind(self.extensions) {
                    self.settings.values_mut(&kind).strength = adjusted.value;
                }
            }
        }
        if adjusted.is_over {
            self.settings.adjusting = None;
            self.painting.is_held = true;
            self.painting.adjusted = Some(frame);
        }
        if self.response.rect.contains(adjusting.start) {
            self.draw_brush(ui, adjusting.start);
        }
        true
    }

    /// Paints from a press, or chooses what to copy. If the other panel was hidden before the end
    /// of its stroke, that stroke ends first.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `shown` - What is under the mouse.
    /// * `place` - Where the button went down, on the screen.
    /// * `modifiers` - The keys that are held.
    /// * `moves` - What the user did since the press.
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
        if let Some(old) = self.painting.stroke.take().filter(|it| self.is_current(it)) {
            return self.finish(old);
        }
        if held.kind.has_source && modifiers.command {
            let source = shown.source_at(&mut self.painting.surfaces, self.settings, place);
            self.settings.source = source;
            return self.wait(ui, moves);
        }
        let source = self.settings.source.as_ref();
        let source = source.and_then(|source| Some(shown.place_of(source)? - place));
        let Some(mut active) = self.start(ui, held.kind.id, source, modifiers.command) else {
            return;
        };
        let brush = brush_of(
            self.settings,
            &held,
            self.target,
            active.is_inverted,
            active.source,
        );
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
                self.wait(ui, moves);
            }
        }
    }

    /// The current brush, or the one that comes with Shift.
    ///
    /// # Arguments
    ///
    /// * `modifiers` - The keys that are held.
    fn held(&self, modifiers: Modifiers) -> Option<Held> {
        let mut kind = self.settings.kind(self.extensions)?;
        if modifiers.shift {
            let all = brushes(self.extensions);
            kind = all.into_iter().find(|kind| kind.is_quick).unwrap_or(kind);
        }
        self.settings.hold(kind, self.extensions)
    }

    /// Prepares a stroke. `None` if there is no image to paint.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `brush` - Its id.
    /// * `source` - From the brush to what it copies.
    /// * `is_inverted` - Whether it paints with the other color.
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
        Some(Active {
            image: name.clone(),
            brush,
            stroke: new_stroke(self.world, name, seams)?,
            place: self.place,
            origin: assets.origin::<Image>(name)?,
            edits: image.edits(),
            source,
            is_inverted,
            frame: ui.ctx().cumulative_frame_nr(),
        })
    }

    /// Moves the brush, unless the stroke is over. It is over if something else changed the image,
    /// because its pixels are not known anymore. It is finished if the view was hidden meanwhile,
    /// or shows something else.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `shown` - What is under the mouse.
    /// * `moves` - What the user did, in order.
    fn go_on(&mut self, ui: &Ui, shown: &impl Shown, moves: Vec<Move>) {
        let stroke = self.painting.stroke.take();
        let Some(mut active) = stroke.filter(|active| self.is_current(active)) else {
            return;
        };
        let frame = ui.ctx().cumulative_frame_nr();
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

    /// Moves the brush through each place, until the button goes up. The button may have gone up
    /// out of the window, which ends the stroke too.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `shown` - What is under the mouse.
    /// * `active` - The stroke that goes on.
    /// * `moves` - What the user did, in order.
    fn follow(&mut self, ui: &Ui, shown: &impl Shown, mut active: Active, moves: Vec<Move>) {
        let end = moves.iter().position(|it| matches!(it, Move::Release(_)));
        let (now, later) = moves.split_at(end.map_or(moves.len(), |end| end + 1));
        let all = brushes(self.extensions);
        let kind = all.into_iter().find(|kind| kind.id == active.brush);
        let held = kind.and_then(|kind| self.settings.hold(kind, self.extensions));
        if let Some(held) = held.filter(|_| !now.is_empty()) {
            let brush = brush_of(
                self.settings,
                &held,
                self.target,
                active.is_inverted,
                active.source,
            );
            let canvases = shown.canvases(&mut self.painting.surfaces, self.settings);
            for step in now {
                let place = to_vec(step.place());
                active.stroke.go_to(place, &brush, &canvases);
            }
        }
        self.show(&mut active);
        let is_down = ui.input(|input| input.pointer.primary_down());
        if end.is_none() && is_down {
            self.painting.stroke = Some(active);
        } else {
            self.finish(active);
            self.painting.is_held = false;
            self.wait(ui, later.to_vec());
        }
    }

    /// Whether nothing but the stroke changed the image.
    ///
    /// # Arguments
    ///
    /// * `active` - The stroke that goes on.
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
    ///
    /// # Arguments
    ///
    /// * `active` - The stroke that goes on.
    fn show(&mut self, active: &mut Active) {
        let patches = active.stroke.take_changes();
        if !patches.is_empty() {
            active.edits += patches.len() as u64;
            let image = active.image.clone();
            self.commands.preview(ReplacePixels::new(image, patches));
        }
    }

    /// The whole stroke becomes a single change.
    ///
    /// # Arguments
    ///
    /// * `active` - The stroke that is over.
    fn finish(&mut self, active: Active) {
        let finished = active.stroke.finish();
        if finished.after.is_empty() {
            return;
        }
        let image = active.image;
        self.commands
            .preview(ReplacePixels::new(&image, finished.before));
        let patches = finished.after;
        let change = ReplacePixels::new(image, patches);
        self.commands.run(tr("Paint"), change);
    }

    /// Takes back the whole stroke.
    ///
    /// # Arguments
    ///
    /// * `active` - The stroke to give up.
    fn cancel(&mut self, active: Active) {
        let patches = active.stroke.finish().before;
        let image = active.image;
        self.commands.preview(ReplacePixels::new(image, patches));
        self.painting.is_held = true;
    }

    /// Paints with the color of the image from now on, or with its level where there is no color.
    ///
    /// # Arguments
    ///
    /// * `shown` - What is under the mouse.
    /// * `place` - On the screen.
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
        if self.target.part.is_color {
            self.settings.colors[0] = [pixel[0], pixel[1], pixel[2]];
            return;
        }
        let channel = self.target.part.channels.iter().position(|it| *it);
        if let Some(channel) = channel {
            self.settings.levels[0] = f32::from(pixel[channel]) / 255.0;
        }
    }

    /// Shows the brush under the mouse.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `center` - On the screen.
    fn draw_brush(&self, ui: &Ui, center: Pos2) {
        let Some(kind) = self.settings.kind(self.extensions) else {
            return;
        };
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        if kind.reach == Reach::Area {
            return;
        }
        let strength = self.settings.values(&kind).strength;
        let painter = ui.painter_at(self.response.rect);
        draw_circles(&painter, center, self.settings.radius, strength);
    }
}
