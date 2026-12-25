//! What the mouse and the keyboard do with a brush, in the view as on the image.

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
    /// Returns whether the mouse is for the brush. `is_free` tells that nothing else is under
    /// it.
    pub fn work(&mut self, ui: &Ui, shown: &impl Shown, is_free: bool) -> bool {
        if self.adjust(ui) {
            return true;
        }
        let pointer = ui.input(|input| input.pointer.latest_pos());
        if self.go_on(ui, shown, pointer) {
            return true;
        }
        let is_down = ui.input(|input| input.pointer.primary_down());
        // The frame where the button goes up is still for the brush.
        let was_held = self.painting.is_held;
        self.painting.is_held = was_held && is_down;
        let Some(pointer) = self.response.hover_pos().filter(|_| is_free || was_held) else {
            return was_held;
        };
        self.keys(ui, shown, pointer);
        if self.is_pressed(ui) {
            self.press(ui, shown, pointer);
            self.painting.is_held = true;
        }
        self.draw_brush(ui, pointer);
        was_held || self.painting.is_held
    }

    /// Alt is for turning around the object.
    fn is_pressed(&self, ui: &Ui) -> bool {
        self.response.is_pointer_button_down_on()
            && ui.input(|input| input.pointer.primary_pressed() && !input.modifiers.alt)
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

    fn press(&mut self, ui: &Ui, shown: &impl Shown, pointer: Pos2) {
        let place = to_vec(pointer);
        let modifiers = ui.input(|input| input.modifiers);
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
                self.show(&mut active);
                self.painting.stroke = Some(active);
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
    fn go_on(&mut self, ui: &Ui, shown: &impl Shown, pointer: Option<Pos2>) -> bool {
        let is_ours = |active: &Active| active.place == self.place;
        if !self.painting.stroke.as_ref().is_some_and(is_ours) {
            return false;
        }
        let Some(mut active) = self.painting.stroke.take() else {
            return false;
        };
        // Something else changed the image: the stroke does not know its pixels anymore.
        if !self.is_current(&active) {
            return true;
        }
        let frame = ui.ctx().cumulative_frame_nr();
        // The view was hidden meanwhile, or shows something else.
        let is_going_on =
            active.frame + 1 >= frame && self.target.image.as_ref() == Ok(&active.image);
        if !is_going_on {
            self.finish(active);
            return true;
        }
        active.frame = frame;
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            self.cancel(active);
            return true;
        }
        let all = brushes(self.extensions);
        let kind = all.into_iter().find(|kind| kind.id == active.brush);
        let held = kind.and_then(|kind| self.settings.hold(kind, self.extensions));
        if let (Some(pointer), Some(held)) = (pointer, held) {
            let brush = self.brush(&held, &active);
            let canvases = shown.canvases(&mut self.painting.surfaces, self.settings);
            active.stroke.go_to(to_vec(pointer), &brush, &canvases);
            self.draw_brush(ui, pointer);
        }
        self.show(&mut active);
        match ui.input(|input| input.pointer.primary_down()) {
            true => self.painting.stroke = Some(active),
            false => self.finish(active),
        }
        true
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
