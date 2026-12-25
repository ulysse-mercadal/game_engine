use crate::changes::{ChangeLook, EDIT, SELECT};
use crate::looks::MENU;
use crate::motion::{Motion, MotionKind};
use crate::operations;
use crate::shape::{Edited, Shape};
use edit_mesh_types::{EditMesh, ReplaceMesh};
use editor_api::egui::{
    Align, Align2, Color32, CursorIcon, Event, FontId, Key, KeyboardShortcut, Layout, Mesh,
    Modifiers, PointerButton, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, UiBuilder, vec2,
};
use editor_api::ui_kit::{Button, Entry, Icon, Theme, empty_state, menu, tool_button, tr};
use editor_api::{Commands, GameState, Level, Panel, PanelContext};
use engine_api::Assets;
use glam::{UVec2, Vec2};
use material_editor_types::{ImagePlace, ImageView};
use scene_types::Image;
use std::sync::Arc;
use uv_types::Element;

/// How close the mouse has to be, in points.
const REACH: f32 = 10.0;
/// More points than this are only drawn when the user looks closer.
const MAX_POINTS: usize = 5_000;
/// Of the place where an image would be, in pixels.
const NO_IMAGE: UVec2 = UVec2::splat(1024);
const ELEMENTS: [(Element, Key, &str); 4] = [
    (Element::Point, Key::Num1, "Points"),
    (Element::Edge, Key::Num2, "Edges"),
    (Element::Face, Key::Num3, "Faces"),
    (Element::Island, Key::Num4, "Islands"),
];
const MOTIONS: [(MotionKind, Key, &str); 3] = [
    (MotionKind::Move, Key::G, "Move"),
    (MotionKind::Turn, Key::R, "Turn"),
    (MotionKind::Resize, Key::S, "Resize"),
];

/// The texture coordinates of the mesh that is edited.
#[derive(Default)]
pub struct UvPanel {
    view: ImageView,
    element: Element,
    shape: Option<Shape>,
    gesture: Option<Gesture>,
    /// Where the user started a rectangle.
    corner: Option<Pos2>,
}

/// Points that follow the mouse.
struct Gesture {
    motion: Motion,
    path: String,
    /// What the user sees meanwhile.
    shown: Arc<EditMesh>,
    places: Vec<Vec2>,
    /// It ends when the button goes up, instead of with a click.
    is_held: bool,
}

/// What a panel needs to change the mesh.
struct Work<'a> {
    commands: &'a mut Commands,
    path: &'a str,
}

impl Work<'_> {
    fn run(&mut self, label: &str, mesh: EditMesh) {
        self.commands
            .run(tr(label), ReplaceMesh::new(self.path, mesh));
    }
}

impl Panel for UvPanel {
    fn title(&self) -> &str {
        "UV"
    }

    fn icon(&self) -> Icon {
        Icon::Grid
    }

    fn is_full(&self) -> bool {
        true
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let edited = Edited::find(ctx.world, ctx.selection);
        self.follow(edited.as_ref());
        let Some(edited) = edited else {
            let help = tr("Select an object whose mesh can be edited.");
            return empty_state(ui, Icon::Grid, tr("No mesh to edit"), help);
        };
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let Some(place) = self.image(ui, ctx, &response, &edited) else {
            return;
        };
        self.draw(ui, &place);
        if ctx.game == GameState::Stopped {
            let mut work = Work {
                commands: ctx.commands,
                path: &edited.path,
            };
            self.work(ui, &response, &place, &mut work);
        }
        self.controls(ui, ctx, area, &edited);
    }
}

impl UvPanel {
    /// Computes what is shown again if the mesh changed.
    fn follow(&mut self, edited: Option<&Edited>) {
        let Some(edited) = edited else {
            self.shape = None;
            self.gesture = None;
            return;
        };
        if let Some(gesture) = &self.gesture {
            if Arc::ptr_eq(&gesture.shown, &edited.mesh) {
                return;
            }
            // Something else changed it: what the user was doing makes no sense anymore.
            self.gesture = None;
        }
        let is_known = |shape: &Shape| Arc::ptr_eq(&shape.mesh, &edited.mesh);
        if !self.shape.as_ref().is_some_and(is_known) {
            self.shape = Shape::new(edited.mesh.clone());
        }
    }

    fn image(
        &mut self,
        ui: &Ui,
        ctx: &PanelContext,
        response: &Response,
        edited: &Edited,
    ) -> Option<ImagePlace> {
        let assets = ctx.world.resource::<Assets>()?;
        let name = edited.image.as_deref();
        let image = name.and_then(|name| assets.get::<Image>(name));
        let size = image.map_or(NO_IMAGE, |image| UVec2::from(image.size()));
        let place = self.view.follow(ui, response, size);
        self.view.draw(ui, &place, &assets, name);
        Some(place)
    }

    fn draw(&self, ui: &Ui, place: &ImagePlace) {
        let painter = ui.painter_at(place.area);
        let theme = Theme::of(ui);
        painter.rect_stroke(
            place.rect(),
            0.0,
            Stroke::new(1.0, theme.outline),
            StrokeKind::Outside,
        );
        let Some(shape) = &self.shape else {
            return;
        };
        let places = self.gesture.as_ref().map(|gesture| &gesture.places);
        let places = places.unwrap_or(&shape.points.places);
        let on_screen: Vec<_> = places.iter().map(|uv| place.on_screen(*uv)).collect();
        let is_selected = |point: u32| shape.selected[point as usize];
        let mut faces = Mesh::default();
        let fill = theme.green.gamma_multiply(0.25);
        for face in shape.points.faces() {
            let points = shape.points.face_points(&shape.mesh, *face);
            if points.clone().all(is_selected) {
                let first = faces.vertices.len() as u32;
                points
                    .clone()
                    .for_each(|it| faces.colored_vertex(on_screen[it as usize], fill));
                for corner in 2..points.count() as u32 {
                    faces.add_triangle(first, first + corner - 1, first + corner);
                }
            }
        }
        painter.add(faces);
        for side in shape.points.sides() {
            let ends = side.points.map(|point| on_screen[point as usize]);
            if !Rect::from_two_pos(ends[0], ends[1]).intersects(place.area) {
                continue;
            }
            let line = match side {
                _ if side.points.into_iter().all(is_selected) => Stroke::new(2.0, theme.green),
                side if side.is_cut => Stroke::new(1.5, theme.warning),
                _ => Stroke::new(1.0, Color32::from_white_alpha(130)),
            };
            painter.line_segment(ends, line);
        }
        let seen = on_screen
            .iter()
            .zip(0..)
            .filter(|(it, _)| place.area.contains(**it));
        if seen.clone().take(MAX_POINTS + 1).count() <= MAX_POINTS {
            for (center, point) in seen {
                let color = match () {
                    () if is_selected(point) => theme.green,
                    () if shape.pinned[point as usize] => theme.error,
                    () => Color32::WHITE,
                };
                let radius = if shape.pinned[point as usize] {
                    4.0
                } else {
                    2.5
                };
                painter.circle(*center, radius, color, Stroke::new(1.0, Color32::BLACK));
            }
        }
    }

    /// The mouse and the keyboard.
    fn work(&mut self, ui: &Ui, response: &Response, place: &ImagePlace, work: &mut Work) {
        let Some(shape) = &self.shape else {
            return;
        };
        let pointer = ui.input(|input| input.pointer.latest_pos());
        if let Some(gesture) = self.gesture.take() {
            self.gesture = gesture.go_on(ui, shape, place, pointer, work);
            return;
        }
        if let Some(corner) = self.corner {
            self.corner = drag_box(ui, shape, place, self.element, corner, pointer, work);
            return;
        }
        let Some(pointer) = response.hover_pos() else {
            return;
        };
        let modifiers = ui.input(|input| input.modifiers);
        if response.drag_started_by(PointerButton::Primary) && !modifiers.alt {
            let start = ui
                .input(|input| input.pointer.press_origin())
                .unwrap_or(pointer);
            let picked = pick(shape, place, self.element, start);
            let is_on_selected = picked.iter().any(|point| shape.selected[*point as usize]);
            if is_on_selected && modifiers.is_none() {
                self.gesture = Gesture::new(MotionKind::Move, shape, place, start, work.path, true);
            } else {
                self.corner = Some(start);
            }
            return;
        }
        if response.clicked() {
            let picked = pick(shape, place, self.element, pointer);
            if let Some(selected) = click(&shape.selected, &picked, modifiers) {
                work.run("Select", shape.with_selected(&selected));
            }
            return;
        }
        self.keys(ui, place, pointer, work);
    }

    fn keys(&mut self, ui: &Ui, place: &ImagePlace, pointer: Pos2, work: &mut Work) {
        let Some(shape) = &self.shape else {
            return;
        };
        for (element, key, _) in ELEMENTS {
            if is_pressed(ui, Modifiers::NONE, key) {
                self.element = element;
            }
        }
        for (kind, key, _) in MOTIONS {
            if is_pressed(ui, Modifiers::NONE, key) {
                self.gesture = Gesture::new(kind, shape, place, pointer, work.path, false);
                return;
            }
        }
        // The island under the mouse.
        for (modifiers, is_added) in [(Modifiers::NONE, true), (Modifiers::SHIFT, false)] {
            if is_pressed(ui, modifiers, Key::L) {
                let mut selected = shape.selected.clone();
                for point in pick(shape, place, Element::Island, pointer) {
                    selected[point as usize] = is_added;
                }
                return work.run("Select", shape.with_selected(&selected));
            }
        }
        for look in SELECT.iter().chain(EDIT) {
            let is_pressed = look
                .key
                .is_some_and(|(modifiers, key)| is_pressed(ui, modifiers, key));
            if is_pressed && let Some(mesh) = look.change.apply(shape) {
                return work.run(look.label, mesh);
            }
        }
    }

    /// The buttons at the top left of the image.
    fn controls(&mut self, ui: &mut Ui, ctx: &mut PanelContext, area: Rect, edited: &Edited) {
        let place = Rect::from_min_size(area.min + vec2(10.0, 10.0), vec2(area.width(), 28.0));
        let layout = Layout::left_to_right(Align::Center);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
        let is_editing = ctx.game == GameState::Stopped && self.gesture.is_none();
        let mut picked = None;
        if self.shape.is_some() {
            let current = ELEMENTS
                .iter()
                .find(|(element, ..)| *element == self.element);
            let label = current.map_or("", |(.., label)| tr(label));
            menu(&Button::new(label).show(&mut ui), |ui| {
                for (element, key, label) in ELEMENTS {
                    let entry = Entry::new(tr(label)).checked(element == self.element);
                    if entry
                        .shortcut(ui.ctx().format_shortcut(&plain(key)))
                        .show(ui)
                        .clicked()
                    {
                        self.element = element;
                    }
                }
            });
            for (title, looks) in [("Selection", SELECT), ("Edit", EDIT)] {
                menu(&Button::new(tr(title)).show(&mut ui), |ui| {
                    picked = change_entries(ui, looks, is_editing).or(picked);
                });
            }
        }
        if let Some((look, shape)) = picked.zip(self.shape.as_ref())
            && let Some(mesh) = look.change.apply(shape)
        {
            let change = ReplaceMesh::new(edited.path.as_str(), mesh);
            ctx.commands.run(tr(look.label), change);
        }
        self.operations(&mut ui, ctx, edited, is_editing);
        let name = tr("Whole image");
        let button = tool_button(&mut ui, Icon::Restart, name, self.view.is_moved());
        if button.on_hover_text(name).clicked() {
            self.view.reset();
        }
    }

    /// What the plugins bring to the menu.
    fn operations(&self, ui: &mut Ui, ctx: &mut PanelContext, edited: &Edited, is_enabled: bool) {
        let mut chosen = None;
        menu(&Button::new(tr(MENU.label)).show(ui), |ui| {
            for (id, entry) in operations::entries(ctx.extensions, &MENU) {
                let line = Entry::new(tr(entry.label)).enabled(is_enabled);
                if line.show(ui).clicked() {
                    chosen = Some((id, entry));
                }
            }
        });
        let Some((id, entry)) = chosen else {
            return;
        };
        match operations::run(ctx.world, &edited.mesh, id, &entry) {
            Ok(mesh) => {
                let change = ReplaceMesh::new(edited.path.as_str(), mesh);
                ctx.commands.run(tr(entry.label), change);
            }
            Err(error) => ctx.messages.add(Level::Error, tr(entry.label), error),
        }
    }
}

impl Gesture {
    /// `None` if nothing is selected.
    fn new(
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
            shown: shape.mesh.clone(),
            places: shape.points.places.clone(),
            is_held,
        })
    }

    /// Returns `None` once it is over.
    fn go_on(
        mut self,
        ui: &Ui,
        shape: &Shape,
        place: &ImagePlace,
        pointer: Option<Pos2>,
        work: &mut Work,
    ) -> Option<Self> {
        self.read_keys(ui);
        let (is_done, is_canceled, by_steps) = ui.input(|input| {
            let is_done = match self.is_held {
                true => !input.pointer.primary_down(),
                false => input.pointer.primary_pressed() || input.key_pressed(Key::Enter),
            };
            let is_canceled = input.key_pressed(Key::Escape) || input.pointer.secondary_pressed();
            (is_done, is_canceled, input.modifiers.command)
        });
        let is_elsewhere = self.path != work.path;
        if is_canceled || is_elsewhere {
            self.show(shape.mesh.clone(), work);
            return None;
        }
        if let Some(pointer) = pointer {
            let change = self.motion.change(place.uv(pointer), by_steps);
            let places = shape.points.places.iter().zip(&shape.selected);
            let places = places.map(|(old, is_selected)| match is_selected {
                true => self.motion.apply(&change, *old),
                false => *old,
            });
            let places: Vec<_> = places.collect();
            self.write(ui, place, &change);
            if places != self.places {
                self.places = places;
                self.show(Arc::new(shape.with_places(&self.places)), work);
            }
        }
        if !is_done {
            ui.ctx().set_cursor_icon(CursorIcon::Move);
            return Some(self);
        }
        if self.places != shape.points.places {
            self.show(shape.mesh.clone(), work);
            let label = MOTIONS.iter().find(|(kind, ..)| *kind == self.motion.kind);
            let label = label.map_or("", |(.., label)| label);
            work.run(label, shape.with_places(&self.places));
        }
        None
    }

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

    fn show(&mut self, mesh: Arc<EditMesh>, work: &mut Work) {
        self.shown = mesh.clone();
        work.commands.preview(ReplaceMesh {
            path: self.path.clone(),
            mesh: Some(mesh),
        });
    }

    /// Says how far it went, at the bottom of the image.
    fn write(&self, ui: &Ui, place: &ImagePlace, change: &crate::motion::Change) {
        let text = match self.motion.kind {
            MotionKind::Move => format!("{:.3}  {:.3}", change.offset.x, change.offset.y),
            MotionKind::Turn => format!("{:.1}°", change.angle.to_degrees()),
            MotionKind::Resize => format!("{:.3}  {:.3}", change.scale.x, change.scale.y),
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

/// Selects what is in a rectangle. Returns where it started until the button goes up.
fn drag_box(
    ui: &Ui,
    shape: &Shape,
    place: &ImagePlace,
    element: Element,
    corner: Pos2,
    pointer: Option<Pos2>,
    work: &mut Work,
) -> Option<Pos2> {
    let pointer = pointer.unwrap_or(corner);
    let area = Rect::from_two_pos(corner, pointer);
    let (is_down, is_canceled, modifiers) = ui.input(|input| {
        let is_canceled = input.key_pressed(Key::Escape);
        (input.pointer.primary_down(), is_canceled, input.modifiers)
    });
    if is_canceled {
        return None;
    }
    if is_down {
        let theme = Theme::of(ui);
        let painter = ui.painter_at(place.area);
        painter.rect_filled(area, 0.0, theme.green.gamma_multiply(0.12));
        let line = Stroke::new(1.0, theme.green);
        painter.rect_stroke(area, 0.0, line, StrokeKind::Inside);
        return Some(corner);
    }
    let corners = [area.min, area.max].map(|corner| place.uv(corner));
    let found = shape
        .points
        .in_box(&shape.mesh, &shape.topology, element, corners);
    let selected = shape.selected.iter().zip(found);
    let selected = selected.map(|(was, is_in)| match modifiers {
        it if it.command => *was && !is_in,
        it if it.shift => *was || is_in,
        _ => is_in,
    });
    let selected: Vec<_> = selected.collect();
    if selected != shape.selected {
        work.run("Select", shape.with_selected(&selected));
    }
    None
}

fn pick(shape: &Shape, place: &ImagePlace, element: Element, mouse: Pos2) -> Vec<u32> {
    let size = place.size.as_vec2() * place.scale;
    let reach = REACH / size.min_element();
    let mouse = place.uv(mouse);
    shape
        .points
        .pick(&shape.mesh, &shape.topology, element, mouse, reach)
}

/// The new selection after a click on some points. Shift adds them, or takes them away if they
/// all were there. `None` if nothing changes.
fn click(selected: &[bool], picked: &[u32], modifiers: Modifiers) -> Option<Vec<bool>> {
    let were_there = picked.iter().all(|point| selected[*point as usize]);
    let mut new = match modifiers.shift {
        true => selected.to_vec(),
        false => vec![false; selected.len()],
    };
    for point in picked {
        new[*point as usize] = !(modifiers.shift && were_there);
    }
    (new != selected).then_some(new)
}

/// Whether the user just pressed a key with exactly these modifiers, not while writing.
fn is_pressed(ui: &Ui, modifiers: Modifiers, key: Key) -> bool {
    let is_busy = ui.ctx().text_edit_focused() || ui.memory(|it| it.top_modal_layer().is_some());
    !is_busy
        && ui.input(|input| {
            input.key_pressed(key)
                && input.modifiers.matches_exact(modifiers)
                && !input.pointer.any_down()
        })
}

fn plain(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::NONE, key)
}

fn change_entries(
    ui: &mut Ui,
    looks: &'static [ChangeLook],
    is_enabled: bool,
) -> Option<&'static ChangeLook> {
    let mut picked = None;
    for look in looks {
        let mut entry = Entry::new(tr(look.label)).enabled(is_enabled);
        if let Some((modifiers, key)) = look.key {
            let shortcut = KeyboardShortcut::new(modifiers, key);
            entry = entry.shortcut(ui.ctx().format_shortcut(&shortcut));
        }
        if entry.show(ui).clicked() {
            picked = Some(look);
        }
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_replaces_the_selection_and_shift_changes_it() {
        let selected = [true, false, false];
        let click = |picked: &[u32], modifiers| click(&selected, picked, modifiers);
        assert_eq!(click(&[1], Modifiers::NONE).unwrap(), [false, true, false]);
        assert_eq!(click(&[1], Modifiers::SHIFT).unwrap(), [true, true, false]);
        assert_eq!(click(&[0], Modifiers::SHIFT).unwrap(), [false; 3]);
        assert_eq!(
            click(&[0, 1], Modifiers::SHIFT).unwrap(),
            [true, true, false]
        );
        assert_eq!(click(&[], Modifiers::NONE).unwrap(), [false; 3]);
        assert!(click(&[0], Modifiers::NONE).is_none());
        assert!(click(&[], Modifiers::SHIFT).is_none());
    }
}
