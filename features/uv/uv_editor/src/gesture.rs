use crate::actions::PlaceUvs;
use crate::motion::{Motion, MotionKind, Moved};
use crate::shape::Shape;
use edit_mesh_types::{EditMesh, ReplaceMesh};
use editor_api::PanelContext;
use editor_api::egui::{
    Align2, Area, CursorIcon, Event, FontId, Id, Key, Order, Pos2, Sense, Ui, vec2,
};
use editor_api::ui_kit::Theme;
use glam::Vec2;
use material_editor_types::ImagePlace;
use std::sync::Arc;

pub const MOTIONS: [(MotionKind, Key, &str); 3] = [
    (MotionKind::Move, Key::G, "Move"),
    (MotionKind::Turn, Key::R, "Turn"),
    (MotionKind::Resize, Key::S, "Resize"),
];

/// Points that follow the mouse. The mesh only shows them, until the user accepts.
pub struct Gesture {
    motion: Motion,
    /// How far it went.
    moved: Moved,
    pub path: String,
    /// The mesh before.
    start: Arc<EditMesh>,
    /// What the user sees meanwhile.
    shown: Arc<EditMesh>,
    pub places: Vec<Vec2>,
    /// It ends when the button goes up, instead of with a click.
    is_held: bool,
}

impl Gesture {
    /// Starts to move, turn or resize the selected points. `None` if there are none.
    ///
    /// # Arguments
    ///
    /// * `kind` - What the mouse does to them.
    /// * `shape` - What the panel shows of the mesh.
    /// * `place` - Where the image is on the screen.
    /// * `start` - Where the mouse is, on the screen.
    /// * `path` - The file of the mesh.
    /// * `is_held` - Whether it ends when the button goes up, instead of with a click.
    pub fn new(
        kind: MotionKind,
        shape: &Shape,
        place: &ImagePlace,
        start: Pos2,
        path: &str,
        is_held: bool,
    ) -> Option<Self> {
        let [low, high] = shape.selected_box()?;
        let size = place.size.as_vec2();
        Some(Self {
            motion: Motion::new(kind, size, place.uv(start), (low + high) / 2.0),
            path: path.to_owned(),
            start: shape.mesh.clone(),
            shown: shape.mesh.clone(),
            places: shape.points.places.clone(),
            moved: Moved::default(),
            is_held,
        })
    }

    /// Whether the mesh is as the gesture found it or as it shows it. Otherwise something else
    /// changed it.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh as it is now.
    pub fn knows(&self, mesh: &Arc<EditMesh>) -> bool {
        [&self.start, &self.shown]
            .iter()
            .any(|it| Arc::ptr_eq(it, mesh))
    }

    /// Follows the mouse and the keyboard for a frame. Returns `None` once it is over.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the panel is drawn.
    /// * `shape` - What the panel shows of the mesh.
    /// * `place` - Where the image is on the screen.
    /// * `pointer` - Where the mouse is, on the screen.
    /// * `ctx` - What the editor gives to the panel.
    pub fn go_on(
        mut self,
        ui: &Ui,
        shape: &Shape,
        place: &ImagePlace,
        pointer: Option<Pos2>,
        ctx: &mut PanelContext,
    ) -> Option<Self> {
        self.read_keys(ui);
        let (is_done, is_canceled) = self.end(ui);
        if is_canceled {
            return None;
        }
        if let Some(pointer) = pointer {
            self.follow(ui, shape, place, pointer);
        }
        if is_done {
            if self.places != shape.points.places {
                ctx.commands.act(&PlaceUvs {
                    by: self.moved.offset,
                    angle: self.moved.angle.to_degrees(),
                    scale: self.moved.scale,
                    center: Some(self.motion.center / self.motion.size),
                    ..PlaceUvs::default()
                });
            }
            return None;
        }
        ctx.commands.hold(ReplaceMesh {
            path: self.path.clone(),
            mesh: Some(self.shown.clone()),
        });
        keep_mouse(ui);
        Some(self)
    }

    /// Whether the user accepts, and whether the user gives up.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the panel is drawn.
    fn end(&self, ui: &Ui) -> (bool, bool) {
        ui.input(|input| {
            let is_done = match self.is_held {
                true => !input.pointer.primary_down(),
                false => input.pointer.primary_pressed() || input.key_pressed(Key::Enter),
            };
            let is_canceled = input.key_pressed(Key::Escape) || input.pointer.secondary_pressed();
            (is_done, is_canceled)
        })
    }

    /// Moves the points to where the mouse asks for.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the panel is drawn.
    /// * `shape` - What the panel shows of the mesh.
    /// * `place` - Where the image is on the screen.
    /// * `pointer` - Where the mouse is, on the screen.
    fn follow(&mut self, ui: &Ui, shape: &Shape, place: &ImagePlace, pointer: Pos2) {
        let by_steps = ui.input(|input| input.modifiers.command);
        let moved = self.motion.change(place.uv(pointer), by_steps);
        let places = shape.points.places.iter().zip(&shape.selected);
        let places = places.map(|(old, is_selected)| match is_selected {
            true => self.motion.apply(&moved, *old),
            false => *old,
        });
        let places: Vec<_> = places.collect();
        self.write(ui, place, &moved);
        self.moved = moved;
        if places != self.places {
            self.shown = Arc::new(shape.with_places(&places));
            self.places = places;
        }
    }

    /// Takes the axes and the numbers that the user writes.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the panel is drawn.
    fn read_keys(&mut self, ui: &Ui) {
        ui.input(|input| {
            for (axis, key) in [Key::X, Key::Y].into_iter().enumerate() {
                if input.key_pressed(key) {
                    self.motion.hold(axis);
                }
            }
            for event in &input.events {
                match event {
                    Event::Text(text) => self.motion.write(text),
                    Event::Key {
                        key: Key::Backspace,
                        pressed: true,
                        ..
                    } => _ = self.motion.typed.pop(),
                    _ => {}
                }
            }
        });
    }

    /// Says how far it went, at the bottom of the image.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the panel is drawn.
    /// * `place` - Where the image is on the screen.
    /// * `moved` - What the gesture does at this frame.
    fn write(&self, ui: &Ui, place: &ImagePlace, moved: &Moved) {
        let text = match self.motion.kind {
            MotionKind::Move => format!("{:.3}  {:.3}", moved.offset.x, moved.offset.y),
            MotionKind::Turn => format!("{:.1}°", moved.angle.to_degrees()),
            MotionKind::Resize => format!("{:.3}  {:.3}", moved.scale.x, moved.scale.y),
        };
        let theme = Theme::of(ui);
        let painter = ui.painter_at(place.area);
        let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), theme.text);
        let bottom = place.area.center_bottom() - vec2(0.0, 24.0);
        let area = Align2::CENTER_CENTER.anchor_size(bottom, galley.size());
        let around = area.expand2(vec2(14.0, 7.0));
        painter.rect_filled(around, around.height() / 2.0, theme.header);
        painter.galley(area.min, galley, theme.text);
    }
}

/// Nothing else gets the mouse meanwhile, nor the keys that depend on where it is.
///
/// # Arguments
///
/// * `ui` - Where the panel is drawn.
fn keep_mouse(ui: &Ui) {
    let window = ui.ctx().content_rect();
    let area = Area::new(Id::unique("uv.gesture")).order(Order::Foreground);
    area.fixed_pos(window.min).show(ui.ctx(), |ui| {
        ui.allocate_rect(window, Sense::click_and_drag());
    });
    ui.ctx().set_cursor_icon(CursorIcon::Move);
}
