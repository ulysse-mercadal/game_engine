//! Selects everything in a part of the screen: a box, a lasso, or a brush.

use crate::operations::replace;
use crate::pick::{Picker, Zone};
use crate::state::Edited;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::Commands;
use editor_api::egui::{
    Color32, Event, Id, InputState, Key, Modifiers, Pos2, Rect, Shape, Stroke, StrokeKind, Ui,
};
use editor_api::ui_kit::{tr, view};
use mesh_tools_types::Selection;
use std::sync::Arc;

const SMALLEST_BRUSH: f32 = 4.0;
/// How far the mouse goes before the lasso has another point.
const LASSO_STEP: f32 = 3.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Area {
    /// `None` until the user presses the button of the mouse.
    Box { start: Option<Pos2>, mode: Mode },
    /// `line` is where the mouse went.
    Lasso { line: Vec<Pos2>, mode: Mode },
    /// `stroke` is what is painted now: it is undone at once.
    Brush { radius: f32, stroke: Option<Id> },
}

/// What happens to the elements that are found.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// They are the only ones selected.
    #[default]
    Replace,
    /// The others stay selected.
    Add,
    /// They are not selected anymore.
    Remove,
    /// The opposite of what they were.
    Toggle,
}

impl Mode {
    /// What a box does to the selection, from the keys that the user holds when they
    /// draw it.
    ///
    /// # Arguments
    ///
    /// * `input` - What the user does.
    pub fn of_box(input: &InputState) -> Self {
        match (input.modifiers.command, input.modifiers.shift) {
            (true, _) => Self::Remove,
            (false, true) => Self::Add,
            (false, false) => Self::Replace,
        }
    }

    /// For a drag with the right button and these keys. `None` if it is not a lasso.
    ///
    /// # Arguments
    ///
    /// * `modifiers` - The keys that are held.
    pub fn of_lasso(modifiers: Modifiers) -> Option<Self> {
        let mode = match modifiers.shift {
            true => Self::Remove,
            false => Self::Add,
        };
        (modifiers.command && !modifiers.alt).then_some(mode)
    }
}

impl Area {
    pub const BRUSH: Self = Self::Brush {
        radius: 25.0,
        stroke: None,
    };

    /// Follows the mouse. Returns what is left to do, or `None` once it ended.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `area` - Where the view is in the window.
    /// * `picker` - What finds the elements in the view.
    /// * `edited` - The mesh that the user changes.
    /// * `domain` - The kind of the elements to select.
    /// * `commands` - What changes the selection.
    pub fn follow(
        self,
        ui: &Ui,
        area: Rect,
        picker: &Picker,
        edited: &Edited,
        domain: Domain,
        commands: &mut Commands,
    ) -> Option<Self> {
        let is_left = ui.input(|input| {
            input.pointer.secondary_pressed()
                || [Key::Escape, Key::Enter]
                    .iter()
                    .any(|key| input.key_pressed(*key))
        });
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let pointer = pointer.filter(|_| !is_left)?;
        match self {
            Self::Box { start, mode } => {
                let start = start.or(ui.input(|input| {
                    let is_pressed = input.pointer.primary_pressed();
                    is_pressed.then_some(pointer)
                }));
                let Some(start) = start else {
                    draw_cross(ui, area, pointer);
                    return Some(Self::Box { start, mode });
                };
                let shape = Rect::from_two_pos(start, pointer);
                if ui.input(|input| input.pointer.primary_down()) {
                    let painter = ui.painter_at(area);
                    let fill = view::SELECTION.gamma_multiply(0.12);
                    painter.rect(shape, 0.0, fill, line(), StrokeKind::Inside);
                    let start = Some(start);
                    return Some(Self::Box { start, mode });
                }
                let found = picker.inside(domain, Zone::Box(shape));
                if let Some(selection) = selected(&edited.mesh, domain, &found, mode) {
                    write(commands, edited, &selection, None);
                }
                None
            }
            Self::Lasso { mut line, mode } => {
                let last = line.last();
                if last.is_none_or(|last| last.distance(pointer) >= LASSO_STEP) {
                    line.push(pointer);
                }
                if ui.input(|input| input.pointer.secondary_down()) {
                    draw_loop(ui, area, &line);
                    return Some(Self::Lasso { line, mode });
                }
                let found = picker.inside(domain, Zone::Lasso(&line));
                if let Some(selection) = selected(&edited.mesh, domain, &found, mode) {
                    write(commands, edited, &selection, None);
                }
                None
            }
            Self::Brush { radius, stroke } => {
                let turned: f32 = ui.input(|input| input.events.iter().map(wheel).sum());
                let radius = (radius * 1.1_f32.powf(turned)).max(SMALLEST_BRUSH);
                let painter = ui.painter_at(area);
                painter.circle_stroke(pointer, radius, line());
                let input = ui.input(|input| {
                    let is_down = input.pointer.primary_down() || input.pointer.middle_down();
                    let is_down = is_down && area.contains(pointer);
                    is_down.then(|| input.modifiers.shift || input.pointer.middle_down())
                });
                let Some(removes) = input else {
                    let stroke = None;
                    return Some(Self::Brush { radius, stroke });
                };
                let frame = ui.ctx().cumulative_frame_nr();
                let stroke = stroke.unwrap_or_else(|| Id::unique(("brush", frame)));
                let mode = if removes { Mode::Remove } else { Mode::Add };
                let found = picker.inside(domain, Zone::Circle(pointer, radius));
                if let Some(selection) = selected(&edited.mesh, domain, &found, mode) {
                    write(commands, edited, &selection, Some(stroke));
                }
                let stroke = Some(stroke);
                Some(Self::Brush { radius, stroke })
            }
        }
    }
}

/// How much the user turned the wheel of the mouse, at most one step at a time.
///
/// # Arguments
///
/// * `event` - What the user did.
fn wheel(event: &Event) -> f32 {
    match event {
        Event::MouseWheel { delta, .. } => delta.y.clamp(-1.0, 1.0),
        _ => 0.0,
    }
}

fn line() -> Stroke {
    Stroke::new(1.0, view::SELECTION)
}

/// Draws a line across the view each way, to see where a box would start.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `area` - Where the view is in the window.
/// * `pointer` - Where the mouse is.
fn draw_cross(ui: &Ui, area: Rect, pointer: Pos2) {
    let painter = ui.painter_at(area);
    let line = Stroke::new(1.0, Color32::GRAY);
    painter.hline(area.x_range(), pointer.y, line);
    painter.vline(pointer.x, area.y_range(), line);
}

/// Draws the line of a lasso, joined to its start.
///
/// # Arguments
///
/// * `ui` - The one of the view.
/// * `area` - Where the image is.
/// * `points` - The points of the line.
fn draw_loop(ui: &Ui, area: Rect, points: &[Pos2]) {
    let shape = Shape::closed_line(points.to_vec(), line());
    ui.painter_at(area).add(shape);
}

/// The selection once these elements are found. `None` if it stays the same.
///
/// # Arguments
///
/// * `mesh` - Where they are, with what is selected now.
/// * `domain` - What they are.
/// * `found` - Their numbers.
/// * `mode` - What to do with them.
pub fn selected(mesh: &EditMesh, domain: Domain, found: &[u32], mode: Mode) -> Option<Selection> {
    let old = Selection::of(mesh);
    let mut list = match mode {
        Mode::Replace => vec![false; mesh.count(domain)],
        _ => old.list(domain).to_vec(),
    };
    for element in found {
        let is_selected = &mut list[*element as usize];
        *is_selected = match mode {
            Mode::Replace | Mode::Add => true,
            Mode::Remove => false,
            Mode::Toggle => !*is_selected,
        };
    }
    let new = Selection::of_elements(mesh, domain, |element| list[element as usize]);
    (new != old).then_some(new)
}

/// Changes the selection of the mesh.
///
/// # Arguments
///
/// * `commands` - What makes the change.
/// * `edited` - The mesh.
/// * `selection` - The new selection.
/// * `stroke` - The gesture that this is a part of. What has the same one is undone together.
fn write(commands: &mut Commands, edited: &Edited, selection: &Selection, stroke: Option<Id>) {
    let mut mesh = (*edited.mesh).clone();
    selection.write(&mut mesh);
    let change = replace(&edited.path, Arc::new(mesh));
    match stroke {
        Some(stroke) => commands.drag(stroke, tr("Select"), change),
        None => commands.run(tr("Select"), change),
    }
}
