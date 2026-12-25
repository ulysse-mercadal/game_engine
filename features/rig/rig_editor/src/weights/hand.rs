use super::settings::WeightSettings;
use super::shown::Shown;
use super::target::Target;
use edit_mesh_types::{EditMesh, ReplaceMesh, StoredMesh};
use editor_api::egui::{CursorIcon, Key, Modifiers, Pos2, Response, Ui};
use editor_api::ui_kit::tr;
use editor_api::{Commands, WorldView};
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
    /// * `world` - where the mesh is
    fn is_current(&self, world: WorldView) -> bool {
        let assets = world.resource::<Assets>();
        let is_same = |mesh: &StoredMesh| Arc::ptr_eq(&mesh.0, &self.now);
        assets.is_some_and(|assets| assets.get::<StoredMesh>(&self.path).is_some_and(is_same))
    }

    /// What gives a mesh to the object.
    ///
    /// # Arguments
    ///
    /// * `mesh` - the new one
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
    /// * `commands` - where changes go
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
    /// * `world` - the scene
    /// * `commands` - where changes go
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
    /// * `ui` - what has the mouse
    pub fn work(&mut self, ui: &Ui) -> bool {
        if self.adjust(ui) {
            return true;
        }
        self.check_stroke(ui);
        let was_held = self.painting.is_held;
        let mut is_click_elsewhere = false;
        for part in by_press(moves(ui)) {
            is_click_elsewhere = self.follow(ui, &part);
        }
        self.show();
        let is_down = ui.input(|input| input.pointer.primary_down());
        if !is_down {
            self.end_stroke();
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
    /// * `ui` - what has the mouse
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
    /// * `ui` - what has the keyboard
    fn check_stroke(&mut self, ui: &Ui) {
        let active = self.painting.stroke.take();
        let Some(mut active) = active.filter(|active| active.is_current(self.world)) else {
            return;
        };
        let frame = ui.ctx().cumulative_frame_nr();
        if active.frame + 1 < frame || active.path != self.target.path {
            return active.finish(self.commands);
        }
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            return self.commands.preview(active.change(&active.before));
        }
        self.commands.hold_shortcuts();
        active.frame = frame;
        self.painting.stroke = Some(active);
    }

    /// Does what the mouse did from one press to the next. Returns whether it was a click where
    /// there is nothing to paint.
    ///
    /// # Arguments
    ///
    /// * `ui` - what has the mouse
    /// * `part` - what the mouse did, in order
    fn follow(&mut self, ui: &Ui, part: &[Move]) -> bool {
        let mut is_click_elsewhere = false;
        for step in part {
            if let Move::Press(place, modifiers) = step {
                self.end_stroke();
                self.start_stroke(ui, *place, *modifiers);
            }
            self.paint(step.place());
            if matches!(step, Move::Release(_)) {
                self.show();
                is_click_elsewhere = self.end_stroke();
            }
        }
        is_click_elsewhere
    }

    /// Starts a stroke, unless the press is for something else: Alt turns around the object, and
    /// Ctrl selects.
    ///
    /// # Arguments
    ///
    /// * `ui` - what has the mouse
    /// * `place` - where the button went down
    /// * `modifiers` - the keys that were held
    fn start_stroke(&mut self, ui: &Ui, place: Pos2, modifiers: Modifiers) {
        let is_ours = self.view.is_pointer_button_down_on() || self.view.clicked();
        let is_ours = is_ours && self.view.rect.contains(place);
        if !is_ours || modifiers.alt || modifiers.command {
            return;
        }
        let Some(kind) = self.kind(modifiers.shift) else {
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
    /// * `is_quick` - whether Shift is held
    fn kind(&self, is_quick: bool) -> Option<WeightBrushKind> {
        let mut all = weight_brushes(self.extensions).into_iter();
        let quick = is_quick.then(|| all.find(|kind| kind.is_quick)).flatten();
        quick.or_else(|| self.settings.kind(self.extensions))
    }

    /// Moves the brush of the stroke, if there is one.
    ///
    /// # Arguments
    ///
    /// * `place` - where it goes on the screen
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
    fn end_stroke(&mut self) -> bool {
        let Some(active) = self.painting.stroke.take() else {
            return false;
        };
        let is_click_elsewhere = !active.has_touched && !active.is_drag;
        active.finish(self.commands);
        is_click_elsewhere
    }

    /// Does what a key that was just pressed asks for.
    ///
    /// # Arguments
    ///
    /// * `ui` - what has the keyboard
    /// * `pointer` - where the mouse is
    fn keys(&mut self, ui: &Ui, pointer: Pos2) {
        if let Some(value) = Adjusted::asked(ui) {
            self.settings.adjusting = Some(Adjusting {
                value,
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
    /// * `pointer` - where to look on the screen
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
    /// * `ui` - what draws it
    /// * `center` - on the screen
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
