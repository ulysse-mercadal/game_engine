use crate::changes::{ChangeLook, EDIT, SELECT};
use crate::draw::draw;
use crate::gesture::{Gesture, MOTIONS};
use crate::looks::MENU;
use crate::motion::MotionKind;
use crate::operations::{self, Running};
use crate::shape::{Edited, Shape};
use edit_mesh_types::{EditMesh, ReplaceMesh};
use editor_api::egui::{
    Align, Key, KeyboardShortcut, Layout, Modifiers, PointerButton, Popup, Pos2, Rect, Response,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, vec2,
};
use editor_api::ui_kit::{Button, Entry, Icon, Theme, empty_state, menu, tool_button, tr};
use editor_api::{Commands, GameState, Level, Panel, PanelContext};
use engine_api::Assets;
use glam::UVec2;
use material_editor_types::{ImagePlace, ImageView};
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

/// What a panel needs to change the mesh.
pub struct Work<'a> {
    pub commands: &'a mut Commands,
    pub path: &'a str,
}

impl Work<'_> {
    /// Nothing if there is no new mesh.
    pub fn run(&mut self, label: &str, mesh: Option<EditMesh>) {
        if let Some(mesh) = mesh {
            let change = ReplaceMesh::new(self.path, mesh);
            self.commands.run(tr(label), change);
        }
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
        if let Some(shape) = &self.shape {
            let gesture = self.gesture.as_ref();
            let places = gesture.map_or(&shape.points.places, |gesture| &gesture.places);
            draw(ui, &place, shape, places);
        }
        if ctx.game == GameState::Stopped {
            let mut work = Work {
                commands: ctx.commands,
                path: &edited.path,
            };
            self.work(ui, &response, &place, &mut work);
        } else {
            self.gesture = None;
            self.corner = None;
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
            self.corner = None;
            return;
        };
        if let Some(gesture) = &self.gesture {
            if gesture.path == edited.path && gesture.knows(&edited.mesh) {
                return;
            }
            // Something else changed it: what the user was doing makes no sense anymore.
            self.gesture = None;
        }
        let is_known = |shape: &Shape| Arc::ptr_eq(&shape.mesh, &edited.mesh);
        if !self.shape.as_ref().is_some_and(is_known) {
            self.corner = None;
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
            if is_pressed {
                return work.run(look.label, look.change.apply(shape));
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
    fn operations(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        edited: &Edited,
        is_enabled: bool,
    ) {
        let is_hovered = ui.rect_contains_pointer(ui.clip_rect());
        self.take_result(ctx, edited);
        let is_enabled = is_enabled && self.running.is_none();
        let button = Button::new(tr(MENU.label)).show(ui);
        let mut keys = MENU.shortcuts.iter();
        if is_hovered && keys.any(|it| is_pressed(ui, it.modifiers, it.logical_key)) {
            Popup::open_id(ui.ctx(), Popup::default_response_id(&button));
        }
        let mut chosen = None;
        menu(&button, |ui| {
            for (look, entry) in operations::entries(ctx.extensions, &MENU) {
                let line = Entry::new(tr(entry.label)).enabled(is_enabled);
                if line.show(ui).clicked() {
                    chosen = Some((look, entry));
                }
            }
        });
        if let Some((look, entry)) = chosen {
            match Running::start(ctx.world, edited, look, &entry) {
                Ok(running) => self.running = Some(running),
                Err(error) => ctx.messages.add(Level::Error, tr(entry.label), error),
            }
        }
        if self.running.is_some() {
            ui.spinner();
        }
    }

    /// Uses what an operation gave, unless the mesh changed meanwhile.
    fn take_result(&mut self, ctx: &mut PanelContext, edited: &Edited) {
        let Some(result) = self.running.as_ref().and_then(Running::result) else {
            return;
        };
        let Some(running) = self.running.take() else {
            return;
        };
        match result {
            Ok(done) if running.is_for(edited) => {
                let change = ReplaceMesh {
                    path: edited.path.clone(),
                    mesh: Some(done.mesh.clone()),
                };
                ctx.commands.run(tr(running.label), change);
                ctx.session.insert(running.into_last(done));
            }
            Ok(_) => {
                let text = tr("The mesh changed meanwhile, so nothing was done.");
                ctx.messages.add(Level::Warning, tr(running.label), text);
            }
            Err(error) => ctx.messages.add(Level::Error, tr(running.label), error),
        }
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
    work.run("Select", shape.with_selected(&selected));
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
