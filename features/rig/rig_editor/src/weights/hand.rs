use super::settings::WeightSettings;
use super::shown::Shown;
use super::target::Target;
use edit_mesh_types::{EditMesh, ReplaceMesh, StoredMesh};
use editor_api::egui::{CursorIcon, Key, Modifiers, Pos2, Response, Ui};
use editor_api::ui_kit::{is_pressed_on, tr};
use editor_api::{Commands, Selection, WorldView};
use engine_api::ecs::Resource;
use engine_api::{Assets, Extensions};
use glam::Vec2;
use paint_editor_types::{
    Adjusted, Adjusting, Move, by_press, draw_circles, is_pressed, moves, resized,
};
use paint_types::BrushPath;
use rig_editor_types::{WeightBrushKind, weight_brushes};
use rig_types::{StrokeTarget, Touch, WeightBrush, WeightStroke};
use scene_editor_types::Projection;
use std::sync::Arc;

/// Distance between two marks, as a part of the width of the brush.
const SPACING: f32 = 0.05;
/// How far from the mouse a vertex can be to take its weight, in points.
const REACH: f32 = 24.0;
/// Further than this, in points, the mouse does more than a click.
const CLICK: f32 = 6.0;

/// What the user is doing. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "rig.weight_painting")]
pub struct Painting {
    stroke: Option<Active>,
    /// The button that is down is for the brush.
    is_held: bool,
    /// The last frame where a stroke changed the mesh for good.
    changed: Option<u64>,
    waiting: Option<Waiting>,
}

/// What the mouse did after the end of a stroke in the same frame. The next stroke has to start
/// from what the first one made, which the scene only has in the next frame.
struct Waiting {
    moves: Vec<Move>,
    /// The one of the mesh.
    path: String,
    frame: u64,
}

/// A stroke that goes on.
struct Active {
    /// The one of the mesh.
    path: String,
    before: Arc<EditMesh>,
    /// What the stroke made of it, as the scene has it now.
    now: Arc<EditMesh>,
    stroke: WeightStroke,
    trail: BrushPath,
    shown: Shown,
    /// Id of the brush. Another one could come with Shift meanwhile.
    brush: &'static str,
    start: Pos2,
    /// Whether the user did more than click.
    is_drag: bool,
    has_touched: bool,
    frame: u64,
}

impl Active {
    /// Whether nothing else changed the mesh.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the mesh is.
    fn is_current(&self, world: WorldView) -> bool {
        let assets = world.resource::<Assets>();
        let is_same = |mesh: &StoredMesh| Arc::ptr_eq(&mesh.0, &self.now);
        assets.is_some_and(|assets| assets.get::<StoredMesh>(&self.path).is_some_and(is_same))
    }

    /// What gives a mesh to the object.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The new one.
    fn change(&self, mesh: &Arc<EditMesh>) -> ReplaceMesh {
        ReplaceMesh {
            path: self.path.clone(),
            mesh: Some(mesh.clone()),
        }
    }

    /// Makes a single change of the whole stroke, that the user can undo.
    ///
    /// # Arguments
    ///
    /// * `commands` - Where changes go.
    fn finish(self, commands: &mut Commands) {
        if !Arc::ptr_eq(&self.before, &self.now) {
            commands.preview(self.change(&self.before));
            commands.run(tr("Paint weights"), self.change(&self.now));
        }
    }
}

impl Painting {
    /// Whether the user is painting now.
    pub fn has_stroke(&self) -> bool {
        self.stroke.is_some()
    }

    /// Ends a stroke that cannot go on, such as when nothing is selected anymore.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `commands` - Where changes go.
    pub fn give_up(&mut self, world: WorldView, commands: &mut Commands) {
        if let Some(active) = self.stroke.take().filter(|it| it.is_current(world)) {
            active.finish(commands);
        }
    }
}

/// Everything that the brush needs for a frame.
pub struct Hand<'a> {
    pub world: WorldView<'a>,
    pub commands: &'a mut Commands,
    pub extensions: &'a Extensions,
    pub selection: &'a mut Selection,
    pub settings: &'a mut WeightSettings,
    pub painting: &'a mut Painting,
    pub target: &'a Target,
    pub projection: &'a Projection,
    /// The whole view.
    pub view: &'a Response,
}

impl Hand<'_> {
    /// Follows the mouse and the keyboard. Returns whether the mouse is for the brush.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    pub fn work(&mut self, ui: &Ui) -> bool {
        if self.adjust(ui) {
            return true;
        }
        self.check_stroke(ui);
        let was_held = self.painting.is_held;
        let moves = self.take_moves(ui);
        let is_click_elsewhere = self.follow(ui, &moves);
        self.show();
        let is_down = ui.input(|input| input.pointer.primary_down());
        if !is_down {
            self.end_stroke(ui);
        }
        let is_taken = was_held || self.painting.is_held;
        self.painting.is_held &= is_down;
        if let Some(pointer) = self.view.hover_pos() {
            self.keys(ui, pointer);
            self.draw_brush(ui, pointer);
        }
        is_taken && !is_click_elsewhere
    }

    /// The mouse changes the size or the strength of the brush, until a click. Returns whether it
    /// does. That click does not paint.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    fn adjust(&mut self, ui: &Ui) -> bool {
        let Some(adjusting) = self.settings.adjusting else {
            return false;
        };
        let adjusted = adjusting.follow(ui);
        *self.settings.adjusted(adjusting.value) = adjusted.value;
        if adjusted.is_over {
            self.settings.adjusting = None;
            self.painting.is_held = true;
        }
        self.draw_brush(ui, adjusting.start);
        true
    }

    /// Ends the stroke if the view was hidden meanwhile or shows something else, forgets it if
    /// something else changed the mesh, and takes it back if the user presses Escape.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the keyboard.
    fn check_stroke(&mut self, ui: &Ui) {
        let active = self.painting.stroke.take();
        let Some(mut active) = active.filter(|active| active.is_current(self.world)) else {
            return;
        };
        let frame = ui.ctx().cumulative_frame_nr();
        if active.frame + 1 < frame || active.path != self.target.path {
            self.painting.changed = Some(frame);
            return active.finish(self.commands);
        }
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            return self.commands.preview(active.change(&active.before));
        }
        self.commands.hold_shortcuts();
        active.frame = frame;
        self.painting.stroke = Some(active);
    }

    /// What the mouse did for the brush: what the last frame left, then what is new. What starts on
    /// something over the view is left out.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    fn take_moves(&mut self, ui: &Ui) -> Vec<Move> {
        let frame = ui.ctx().cumulative_frame_nr();
        let waiting = self.painting.waiting.take();
        let waiting = waiting.filter(|it| it.frame + 1 >= frame && it.path == self.target.path);
        let is_ours = |part: &Vec<Move>| match part.first() {
            Some(Move::Press(place, _)) => is_pressed_on(ui, self.view, *place),
            _ => true,
        };
        let new = by_press(moves(ui)).into_iter().filter(is_ours).flatten();
        waiting
            .into_iter()
            .flat_map(|it| it.moves)
            .chain(new)
            .collect()
    }

    /// Does what the mouse did, until a stroke has to wait for the next frame. Returns whether the
    /// last thing was a click where there is nothing to paint.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `moves` - What the mouse did, in order.
    fn follow(&mut self, ui: &Ui, moves: &[Move]) -> bool {
        let mut is_click_elsewhere = false;
        for (index, step) in moves.iter().enumerate() {
            if let Move::Press(place, modifiers) = step {
                self.end_stroke(ui);
                if self.painting.changed == Some(ui.ctx().cumulative_frame_nr()) {
                    self.wait(ui, &moves[index..]);
                    return false;
                }
                self.press(ui, *place, *modifiers);
            }
            self.paint(step.place());
            if matches!(step, Move::Release(_)) {
                self.show();
                is_click_elsewhere = self.end_stroke(ui);
            }
        }
        is_click_elsewhere
    }

    /// Keeps moves for the next frame.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `moves` - What the mouse did, from a press.
    fn wait(&mut self, ui: &Ui, moves: &[Move]) {
        self.painting.is_held = true;
        self.painting.waiting = Some(Waiting {
            moves: moves.to_vec(),
            path: self.target.path.clone(),
            frame: ui.ctx().cumulative_frame_nr(),
        });
        ui.ctx().request_repaint();
    }

    /// Starts a stroke. With Ctrl, selects the bone that is there instead, if there is one. Alt is
    /// for turning around the object.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `place` - Where the button went down.
    /// * `modifiers` - The keys that were held.
    fn press(&mut self, ui: &Ui, place: Pos2, modifiers: Modifiers) {
        if modifiers.alt {
            return;
        }
        if !modifiers.command {
            return self.start_stroke(ui, place, modifiers.shift);
        }
        if let Some(bone) = self.target.bone_at(self.world, self.projection, place) {
            self.selection.select_all([self.target.object, bone]);
            self.painting.is_held = true;
        }
    }

    /// Starts a stroke, that does nothing until the brush goes somewhere.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `place` - Where the button went down.
    /// * `is_quick` - Whether Shift was held.
    fn start_stroke(&mut self, ui: &Ui, place: Pos2, is_quick: bool) {
        let Some(kind) = self.kind(is_quick) else {
            return;
        };
        let skips_hidden = self.settings.skips_hidden;
        let shown = Shown::new(self.world, self.target, self.projection, skips_hidden);
        let Some(shown) = shown else {
            return;
        };
        let bones = self.target.bones.iter().map(|bone| bone.name.clone());
        let target = StrokeTarget {
            bone: &self.target.bone,
            bones: &bones.collect(),
            is_symmetric: self.settings.is_symmetric,
            keeps_sum: self.settings.keeps_sum,
        };
        self.painting.is_held = true;
        self.painting.stroke = Some(Active {
            path: self.target.path.clone(),
            before: self.target.mesh.clone(),
            now: self.target.mesh.clone(),
            stroke: WeightStroke::new(&self.target.mesh, &target),
            trail: BrushPath::default(),
            shown,
            brush: kind.id,
            start: place,
            is_drag: false,
            has_touched: false,
            frame: ui.ctx().cumulative_frame_nr(),
        });
    }

    /// The current brush, or the one that comes with Shift.
    ///
    /// # Arguments
    ///
    /// * `is_quick` - Whether Shift is held.
    fn kind(&self, is_quick: bool) -> Option<WeightBrushKind> {
        let mut all = weight_brushes(self.extensions).into_iter();
        let quick = is_quick.then(|| all.find(|kind| kind.is_quick)).flatten();
        quick.or_else(|| self.settings.kind(self.extensions))
    }

    /// Moves the brush of the stroke, if there is one.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it goes on the screen.
    fn paint(&mut self, place: Pos2) {
        let Some(active) = &mut self.painting.stroke else {
            return;
        };
        let mut all = weight_brushes(self.extensions).into_iter();
        let Some(kind) = all.find(|kind| kind.id == active.brush) else {
            return;
        };
        let settings = &self.settings;
        let brush = WeightBrush {
            effect: kind.effect,
            weight: settings.weight,
            builds_up: kind.builds_up.unwrap_or(settings.builds_up),
        };
        let falloff = settings.falloff(self.extensions);
        let step = settings.radius * 2.0 * SPACING;
        active.is_drag |= active.start.distance(place) > CLICK;
        for mark in active.trail.go_to(Vec2::new(place.x, place.y), step) {
            let below = active.shown.below(mark.center, settings.radius);
            let touched = below.into_iter().map(|below| Touch {
                vertex: below.vertex,
                amount: settings.strength * falloff(below.distance).clamp(0.0, 1.0),
            });
            let touched: Vec<_> = touched.collect();
            active.has_touched |= !touched.is_empty();
            active.stroke.mark(&touched, &brush);
        }
    }

    /// Puts what the stroke did in the scene, without a way to undo it yet.
    fn show(&mut self) {
        let Some(active) = self.painting.stroke.as_mut() else {
            return;
        };
        if let Some(Ok(mesh)) = active.stroke.take_result() {
            active.now = Arc::new(mesh);
            self.commands.preview(active.change(&active.now));
        }
    }

    /// Ends the stroke, if there is one. Returns whether it was only a click that touched nothing.
    ///
    /// # Arguments
    ///
    /// * `ui` - Tells which frame it is.
    fn end_stroke(&mut self, ui: &Ui) -> bool {
        let Some(active) = self.painting.stroke.take() else {
            return false;
        };
        let is_click_elsewhere = !active.has_touched && !active.is_drag;
        if !Arc::ptr_eq(&active.before, &active.now) {
            self.painting.changed = Some(ui.ctx().cumulative_frame_nr());
        }
        active.finish(self.commands);
        is_click_elsewhere
    }

    /// Does what a key that was just pressed asks for.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the keyboard.
    /// * `pointer` - Where the mouse is.
    fn keys(&mut self, ui: &Ui, pointer: Pos2) {
        if let Some(value) = Adjusted::asked(ui) {
            self.settings.adjusting = Some(Adjusting {
                value,
                limits: value.limits(),
                start: pointer,
                old: *self.settings.adjusted(value),
            });
        }
        self.settings.radius = resized(ui, self.settings.radius);
        if is_pressed(ui, Modifiers::SHIFT, Key::X)
            && let Some(weight) = self.weight_at(pointer)
        {
            self.settings.weight = weight;
        }
    }

    /// The weight of the closest vertex, if one is near.
    ///
    /// # Arguments
    ///
    /// * `pointer` - Where to look on the screen.
    fn weight_at(&self, pointer: Pos2) -> Option<f32> {
        let shown = Shown::new(self.world, self.target, self.projection, true)?;
        let near = shown
            .below(Vec2::new(pointer.x, pointer.y), REACH)
            .into_iter();
        let closest = near.min_by(|a, b| a.distance.total_cmp(&b.distance))?;
        let weights = self.target.mesh.weights();
        let group = weights.group(&self.target.bone);
        Some(group.map_or(0.0, |group| weights.value(closest.vertex, group)))
    }

    /// Shows the brush under the mouse.
    ///
    /// # Arguments
    ///
    /// * `ui` - What draws it.
    /// * `center` - On the screen.
    fn draw_brush(&self, ui: &Ui, center: Pos2) {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        let painter = ui.painter_at(self.view.rect);
        draw_circles(
            &painter,
            center,
            self.settings.radius,
            self.settings.strength,
        );
    }
}
