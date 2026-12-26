//! Selects everything in a part of the screen: a box, a lasso, or a brush.

use crate::operations::replace;
use crate::own_tool::OwnTool;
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

/// The smallest radius of the circle that selects, on the screen.
pub const SMALLEST_BRUSH: f32 = 4.0;
/// How far the mouse goes before the lasso has another point.
const LASSO_STEP: f32 = 3.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Area {
    /// `None` until the user presses the button of the mouse.
    Box { start: Option<Pos2>, mode: Mode },
    /// `line` is where the mouse went.
    Lasso { line: Vec<Pos2>, mode: Mode },
    /// `stroke` is what is painted now: it is undone at once.
    Brush {
        radius: f32,
        stroke: Option<Id>,
        /// What it does to the selection when it ends with the button of the mouse. `None` if it goes on
        /// until a key ends it: then Shift removes.
        held: Option<Mode>,
    },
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
    /// They are the only ones selected, without those that were not selected.
    Intersect,
}

impl Mode {
    /// What a box does to the selection, from the keys that the user holds when they
    /// draw it.
    ///
    /// # Arguments
    ///
    /// * `input` - What the user does.
    /// * `effect` - What it does without keys.
    pub fn of_box(input: &InputState, effect: Self) -> Self {
        match (input.modifiers.command, input.modifiers.shift) {
            (true, _) => Self::Remove,
            (false, true) => Self::Add,
            (false, false) => effect,
        }
    }

    /// What the user can choose for a tool that selects a part of the view, with the names in English. A
    /// circle goes several times over the same elements, so it has less.
    ///
    /// # Arguments
    ///
    /// * `tool` - The tool.
    pub fn effects(tool: OwnTool) -> &'static [(Self, &'static str)] {
        const ALL: [(Mode, &str); 5] = [
            (Mode::Replace, "Replace"),
            (Mode::Add, "Add"),
            (Mode::Remove, "Remove"),
            (Mode::Toggle, "Invert"),
            (Mode::Intersect, "Intersect"),
        ];
        match tool {
            OwnTool::Select | OwnTool::Lasso => &ALL,
            OwnTool::Circle => &ALL[..3],
            OwnTool::Grab | OwnTool::Cursor => &[],
        }
    }

    /// What a circle does when the user presses the button of the mouse.
    ///
    /// # Arguments
    ///
    /// * `input` - What the user does.
    /// * `effect` - What it does without keys, if a circle can.
    pub fn of_circle(input: &InputState, effect: Self) -> Self {
        let can = |(known, _): &(Self, &str)| *known == effect;
        let can = Self::effects(OwnTool::Circle).iter().any(can);
        Self::of_box(input, if can { effect } else { Self::Replace })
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
        let mut finder = Finder {
            picker,
            edited,
            domain,
            commands,
        };
        match self {
            Self::Box { start, mode } => finder.follow_box(ui, area, pointer, start, mode),
            Self::Lasso { line, mode } => finder.follow_lasso(ui, area, pointer, line, mode),
            Self::Brush {
                radius,
                stroke,
                held,
            } => {
                let turned: f32 = ui.input(|input| input.events.iter().map(wheel).sum());
                let radius = (radius * 1.1_f32.powf(turned)).max(SMALLEST_BRUSH);
                let removes =
                    ui.input(|input| input.modifiers.shift || input.pointer.middle_down());
                let mode = match held {
                    Some(Mode::Replace) if stroke.is_some() => Mode::Add,
                    Some(mode) => mode,
                    None if removes => Mode::Remove,
                    None => Mode::Add,
                };
                let is_down =
                    ui.input(|input| input.pointer.primary_down() || input.pointer.middle_down());
                let paints = is_down || held.is_some() && stroke.is_none();
                draw_circle(ui, area, pointer, radius);
                let stroke = match paints && area.contains(pointer) {
                    true => Some(finder.paint(ui, pointer, radius, mode, stroke)),
                    false => stroke.filter(|_| is_down),
                };
                (is_down || held.is_none()).then_some(Self::Brush {
                    radius,
                    stroke,
                    held,
                })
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

/// Finds the elements in an area, and selects them.
struct Finder<'a, 'b> {
    picker: &'a Picker<'b>,
    edited: &'a Edited,
    domain: Domain,
    commands: &'a mut Commands,
}

impl Finder<'_, '_> {
    /// Selects what is in a part of the view.
    ///
    /// # Arguments
    ///
    /// * `zone` - The part of the view.
    /// * `mode` - What happens to the elements that are found.
    /// * `stroke` - What is painted now, if it is with a brush.
    fn select(&mut self, zone: Zone, mode: Mode, stroke: Option<Id>) {
        let found = self.picker.inside(self.domain, zone);
        if let Some(selection) = selected(&self.edited.mesh, self.domain, &found, mode) {
            write(self.commands, self.edited, &selection, stroke);
        }
    }

    /// Draws a box from where the button is pressed, and selects what is inside once it is
    /// released. Returns the box while it goes on.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `area` - Where the view is in the window.
    /// * `pointer` - Where the mouse is.
    /// * `start` - Where the box starts. `None` until the button is pressed.
    /// * `mode` - What happens to the elements inside.
    fn follow_box(
        &mut self,
        ui: &Ui,
        area: Rect,
        pointer: Pos2,
        start: Option<Pos2>,
        mode: Mode,
    ) -> Option<Area> {
        let start = start.or(ui.input(|input| {
            let is_pressed = input.pointer.primary_pressed();
            is_pressed.then_some(pointer)
        }));
        let Some(start) = start else {
            draw_cross(ui, area, pointer);
            return Some(Area::Box { start, mode });
        };
        let shape = Rect::from_two_pos(start, pointer);
        if ui.input(|input| input.pointer.primary_down()) {
            let painter = ui.painter_at(area);
            let fill = view::SELECTION.gamma_multiply(0.12);
            painter.rect(shape, 0.0, fill, line(), StrokeKind::Inside);
            let start = Some(start);
            return Some(Area::Box { start, mode });
        }
        self.select(Zone::Box(shape), mode, None);
        None
    }

    /// Draws a lasso where the mouse goes, and selects what is inside once the button is
    /// released. Returns the lasso while it goes on.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `area` - Where the view is in the window.
    /// * `pointer` - Where the mouse is.
    /// * `points` - Where the mouse went.
    /// * `mode` - What happens to the elements inside.
    fn follow_lasso(
        &mut self,
        ui: &Ui,
        area: Rect,
        pointer: Pos2,
        mut points: Vec<Pos2>,
        mode: Mode,
    ) -> Option<Area> {
        let last = points.last();
        if last.is_none_or(|last| last.distance(pointer) >= LASSO_STEP) {
            points.push(pointer);
        }
        if ui.input(|input| input.pointer.any_down()) {
            draw_loop(ui, area, &points);
            return Some(Area::Lasso { line: points, mode });
        }
        self.select(Zone::Lasso(&points), mode, None);
        None
    }

    /// Selects what is under a circle. Returns the stroke, for what follows
    /// to be undone with it.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `pointer` - Where the mouse is.
    /// * `radius` - The one of the circle.
    /// * `mode` - What happens to the elements that are found.
    /// * `stroke` - What was painted since the button is pressed.
    fn paint(&mut self, ui: &Ui, pointer: Pos2, radius: f32, mode: Mode, stroke: Option<Id>) -> Id {
        let frame = ui.ctx().cumulative_frame_nr();
        let stroke = stroke.unwrap_or_else(|| Id::unique(("brush", frame)));
        self.select(Zone::Circle(pointer, radius), mode, Some(stroke));
        stroke
    }
}

fn line() -> Stroke {
    Stroke::new(1.0, view::SELECTION)
}

/// Draws the circle that selects.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `area` - Where the view is in the window.
/// * `pointer` - Where the mouse is.
/// * `radius` - The one of the circle.
pub fn draw_circle(ui: &Ui, area: Rect, pointer: Pos2, radius: f32) {
    ui.painter_at(area).circle_stroke(pointer, radius, line());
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
        Mode::Replace | Mode::Intersect => vec![false; mesh.count(domain)],
        _ => old.list(domain).to_vec(),
    };
    for element in found {
        let is_selected = &mut list[*element as usize];
        *is_selected = match mode {
            Mode::Replace | Mode::Add => true,
            Mode::Remove => false,
            Mode::Toggle => !*is_selected,
            Mode::Intersect => old.list(domain)[*element as usize],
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
