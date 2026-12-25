use crate::actions::{EditUvs, SelectUvs};
use crate::changes::{ChangeLook, EDIT, SELECT};
use crate::draw::draw;
use crate::gesture::{Gesture, MOTIONS};
use crate::looks::MENU;
use crate::motion::MotionKind;
use crate::operations::{self, Running};
use crate::shape::{Edited, Shape};
use editor_api::egui::{
    Align, Event, Key, KeyboardShortcut, Layout, Modifiers, PointerButton, Popup, Pos2, Rect,
    Response, Sense, Stroke, StrokeKind, Ui, UiBuilder, vec2,
};
use editor_api::ui_kit::{Button, Entry, Icon, Theme, empty_state, menu, tool_button, tr};
use editor_api::{GameState, Level, Panel, PanelContext};
use engine_api::Assets;
use glam::UVec2;
use material_editor_types::{ImagePlace, ImageView};
use modeling_editor_types::{KeptSettings, ReadyOperation};
use scene_types::Image;
use std::sync::Arc;
use uv_types::Element;

/// How close the mouse has to be, in points.
const REACH: f32 = 10.0;
/// Of the place where an image would be, in pixels.
const NO_IMAGE: UVec2 = UVec2::splat(1024);
const ELEMENTS: [(Element, Key, &str); 4] = [
    (Element::Point, Key::Num1, "Points"),
    (Element::Edge, Key::Num2, "Edges"),
    (Element::Face, Key::Num3, "Faces"),
    (Element::Island, Key::Num4, "Islands"),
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
    running: Option<Running>,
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
        let is_changed = !is_used(ui) && self.take_result(ctx);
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
        if let Some(shape) = &self.shape {
            let gesture = self.gesture.as_ref();
            let places = gesture.map_or(&shape.points.places, |gesture| &gesture.places);
            draw(ui, &place, shape, places);
        }
        if is_changed {
            ui.request_repaint();
        } else if ctx.game == GameState::Stopped {
            self.work(ui, &response, &place, ctx, &edited.path);
        } else {
            self.gesture = None;
            self.corner = None;
        }
        self.controls(ui, ctx, area, &edited);
    }
}

impl UvPanel {
    /// Computes what is shown again if the mesh changed.
    /// If something else than the gesture changed it, what the user was doing makes no sense
    /// anymore, and stops.
    ///
    /// # Arguments
    ///
    /// * `edited` - The mesh to show, if there is one.
    fn follow(&mut self, edited: Option<&Edited>) {
        let Some(edited) = edited else {
            self.shape = None;
            self.gesture = None;
            self.corner = None;
            return;
        };
        if let Some(gesture) = &self.gesture {
            if gesture.path == edited.path && gesture.knows(&edited.mesh) {
                return;
            }
            self.gesture = None;
        }
        let is_known = |shape: &Shape| Arc::ptr_eq(&shape.mesh, &edited.mesh);
        if !self.shape.as_ref().is_some_and(is_known) {
            self.corner = None;
            self.shape = Shape::new(edited.mesh.clone());
        }
    }

    /// Draws the image, and returns where it is. `None` if there are no assets.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the panel is drawn.
    /// * `ctx` - What the editor gives to the panel.
    /// * `response` - The place of the panel, that the user can drag to look elsewhere.
    /// * `edited` - The mesh that is shown.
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

    /// Does what the mouse and the keyboard ask for.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the panel is drawn.
    /// * `response` - The place of the image, that the user can click and drag.
    /// * `place` - Where the image is on the screen.
    /// * `ctx` - What the editor gives to the panel.
    /// * `path` - The file of the mesh.
    fn work(
        &mut self,
        ui: &Ui,
        response: &Response,
        place: &ImagePlace,
        ctx: &mut PanelContext,
        path: &str,
    ) {
        let Some(shape) = &self.shape else {
            return;
        };
        let pointer = ui.input(|input| input.pointer.latest_pos());
        if let Some(gesture) = self.gesture.take() {
            self.gesture = gesture.go_on(ui, shape, place, pointer, ctx);
            return;
        }
        if let Some(corner) = self.corner {
            self.corner = drag_box(ui, shape, place, self.element, corner, pointer, ctx);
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
                self.gesture = Gesture::new(MotionKind::Move, shape, place, start, path, true);
            } else {
                self.corner = Some(start);
            }
            return;
        }
        if response.clicked() {
            let picked = pick(shape, place, self.element, pointer);
            if let Some(selected) = click(&shape.selected, &picked, modifiers) {
                select(ctx, shape, &selected);
            }
            return;
        }
        self.keys(ui, place, pointer, ctx, path);
    }

    /// Does what a key that was just pressed asks for.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the panel is drawn.
    /// * `place` - Where the image is on the screen.
    /// * `pointer` - Where the mouse is, on the screen.
    /// * `ctx` - What the editor gives to the panel.
    /// * `path` - The file of the mesh.
    fn keys(
        &mut self,
        ui: &Ui,
        place: &ImagePlace,
        pointer: Pos2,
        ctx: &mut PanelContext,
        path: &str,
    ) {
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
                self.gesture = Gesture::new(kind, shape, place, pointer, path, false);
                return;
            }
        }
        for (modifiers, is_added) in [(Modifiers::NONE, true), (Modifiers::SHIFT, false)] {
            if is_pressed(ui, modifiers, Key::L) {
                let mut selected = shape.selected.clone();
                for point in pick(shape, place, Element::Island, pointer) {
                    selected[point as usize] = is_added;
                }
                return select(ctx, shape, &selected);
            }
        }
        for look in SELECT.iter().chain(EDIT) {
            let is_pressed = look
                .key
                .is_some_and(|(modifiers, key)| is_pressed(ui, modifiers, key));
            if is_pressed {
                return edit(ctx, look);
            }
        }
    }

    /// The buttons at the top left of the image.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the panel is drawn.
    /// * `ctx` - What the editor gives to the panel.
    /// * `area` - The place of the panel.
    /// * `edited` - The mesh that is shown.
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
        if let Some(look) = picked {
            edit(ctx, look);
        }
        self.operations(&mut ui, ctx, edited, is_editing);
        let name = tr("Whole image");
        let button = tool_button(&mut ui, Icon::Restart, name, self.view.is_moved());
        if button.on_hover_text(name).clicked() {
            self.view.reset();
        }
    }

    /// What the plugins bring to the menu.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the panel is drawn.
    /// * `ctx` - What the editor gives to the panel.
    /// * `edited` - The mesh that is shown.
    /// * `is_enabled` - Whether the mesh can be changed now.
    fn operations(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        edited: &Edited,
        is_enabled: bool,
    ) {
        let is_hovered = ui.rect_contains_pointer(ui.clip_rect());
        let is_enabled = is_enabled && self.running.is_none();
        let button = Button::new(tr(MENU.label)).show(ui);
        let mut keys = MENU.shortcuts.iter();
        if is_hovered && keys.any(|it| is_pressed(ui, it.modifiers, it.logical_key)) {
            Popup::open_id(ui.ctx(), Popup::default_response_id(&button));
        }
        let mut chosen = None;
        menu(&button, |ui| {
            for (look, entry) in operations::entries(ctx.world, ctx.extensions, &MENU) {
                let line = Entry::new(tr(entry.label)).enabled(is_enabled);
                if line.show(ui).clicked() {
                    chosen = Some((look, entry));
                }
            }
        });
        if let Some((look, entry)) = chosen {
            match operations::start(ctx, edited, look, &entry) {
                Ok(running) => self.running = Some(running),
                Err(error) => ctx.messages.add(Level::Error, tr(entry.label), error),
            }
        }
        if self.running.is_some() {
            ui.spinner();
        }
    }

    /// Uses what an operation gave, unless the mesh changed meanwhile, and returns whether it
    /// changes the mesh. It waits for the end of the game, since it would not be undone with the
    /// rest when the game stops, and for the end of a gesture, which has its own mesh.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the editor gives to the panel.
    fn take_result(&mut self, ctx: &mut PanelContext) -> bool {
        if ctx.game != GameState::Stopped || self.gesture.is_some() {
            return false;
        }
        let running = self.running.as_ref();
        let Some(result) = running.and_then(|running| running.work.take()) else {
            return false;
        };
        let Some(running) = self.running.take() else {
            return false;
        };
        let operation = running.work.operation();
        let label = tr(operation.label);
        match result {
            Ok(mesh) if operation.is_current(ctx.world) => {
                let action = running.action.clone();
                let kept = ctx.session.get_or_default::<KeptSettings>();
                kept.keep(&action.settings.0, &operation.look.kept);
                ctx.session.insert(ReadyOperation {
                    action: action.clone(),
                    mesh: operation.result.clone(),
                    base: operation.base.clone(),
                    result: Ok(mesh),
                });
                ctx.commands.act_late(&action);
                return true;
            }
            Ok(_) => {
                let text = tr("The mesh changed meanwhile, so nothing was done.");
                ctx.messages.add(Level::Warning, label, text);
            }
            Err(error) => ctx.messages.add(Level::Error, label, error),
        }
        false
    }
}

/// Selects points instead of those that are selected.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to the panel.
/// * `shape` - What the panel shows of the mesh.
/// * `selected` - Whether each point is selected.
fn select(ctx: &mut PanelContext, shape: &Shape, selected: &[bool]) {
    if selected != shape.selected {
        let points = (0..).zip(selected);
        let points = points.filter_map(|(index, is_in)| is_in.then_some(index));
        ctx.commands.act(&SelectUvs {
            points: points.collect(),
            ..SelectUvs::default()
        });
    }
}

/// Does a change of a menu to the selected points.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to the panel.
/// * `look` - The line of the menu.
fn edit(ctx: &mut PanelContext, look: &ChangeLook) {
    ctx.commands.act(&EditUvs {
        object: None,
        change: look.change,
    });
}

/// Selects what is in a rectangle. Returns where it started until the button goes up.
///
/// # Arguments
///
/// * `ui` - Where the panel is drawn.
/// * `shape` - What the panel shows of the mesh.
/// * `place` - Where the image is on the screen.
/// * `element` - What the user works on, from points to islands.
/// * `corner` - Where the rectangle started, on the screen.
/// * `pointer` - Where the mouse is, on the screen.
/// * `ctx` - What the editor gives to the panel.
fn drag_box(
    ui: &Ui,
    shape: &Shape,
    place: &ImagePlace,
    element: Element,
    corner: Pos2,
    pointer: Option<Pos2>,
    ctx: &mut PanelContext,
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
    select(ctx, shape, &selected);
    None
}

/// The points of what is under the mouse, or close to it.
///
/// # Arguments
///
/// * `shape` - What the panel shows of the mesh.
/// * `place` - Where the image is on the screen.
/// * `element` - What the user works on, from points to islands.
/// * `mouse` - Where it is, on the screen.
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
///
/// # Arguments
///
/// * `selected` - Whether each point is selected.
/// * `picked` - The points under the mouse.
/// * `modifiers` - The keys that are held.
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
///
/// # Arguments
///
/// * `ui` - Where the panel is drawn.
/// * `modifiers` - The keys to hold, and no others.
/// * `key` - The key to press.
fn is_pressed(ui: &Ui, modifiers: Modifiers, key: Key) -> bool {
    let is_busy = ui.ctx().text_edit_focused() || ui.memory(|it| it.top_modal_layer().is_some());
    !is_busy
        && ui.input(|input| {
            input.key_pressed(key)
                && input.modifiers.matches_exact(modifiers)
                && !input.pointer.any_down()
        })
}

/// The shortcut of a key alone.
///
/// # Arguments
///
/// * `key` - The key to press.
fn plain(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::NONE, key)
}

/// The lines of a menu. Returns the one that was just clicked.
///
/// # Arguments
///
/// * `ui` - Where the panel is drawn.
/// * `looks` - What the lines do.
/// * `is_enabled` - Whether the mesh can be changed now.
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

/// Whether the user presses or releases something, or holds the mouse. The mesh cannot change in this
/// frame, since what the user asks for is about the one that is shown.
///
/// # Arguments
///
/// * `ui` - Where the panel is drawn.
fn is_used(ui: &Ui) -> bool {
    ui.input(|input| {
        let is_use =
            |event: &Event| matches!(event, Event::Key { .. } | Event::PointerButton { .. });
        input.pointer.any_down() || input.events.iter().any(is_use)
    })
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
