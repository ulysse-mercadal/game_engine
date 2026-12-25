//! What is drawn over the image of the scene.

use crate::hierarchy::name;
use crate::orbit::Side;
use crate::picking::bounds;
use editor_api::egui::{
    Align2, Color32, FontId, Id, Popup, Pos2, Rect, Role, Sense, Shape, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2, vec2,
};
use editor_api::egui::{Margin, RichText, StrokeKind};
use editor_api::ui_kit::{
    Button, ButtonKind, CHEVRON, Icon, SMALL, Theme, empty_state, error_details, line_text,
    line_top, semibold, size, tr, tr_with, view,
};
use editor_api::{Level, Outline, PanelContext};
use engine_api::ecs::{Entity, catch_panic};
use glam::Vec3;
use scene_editor_types::Projection;

const PILL_HEIGHT: f32 = 28.0;

/// A button on the image, that opens a menu. The caller shows the menu.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `icon` - The icon.
/// * `label` - The current choice, that is written on it.
/// * `name` - What it chooses, for screen readers.
pub fn menu_button(ui: &mut Ui, icon: Icon, label: &str, name: &str) -> editor_api::egui::Response {
    let theme = Theme::of(ui);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), semibold(12.0), theme.text);
    let space = vec2(galley.size().x + 63.0, PILL_HEIGHT);
    let (area, response) = ui.allocate_exact_size(space, Sense::click());
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, true, name);
        info.current_text_value = Some(label.to_owned());
        info
    });
    pill(ui, area, theme.panel);
    if response.hovered() || Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response)) {
        pill(ui, area.shrink(2.0), theme.button);
    }
    if response.has_focus() {
        let (radius, kind) = (area.height() / 2.0, StrokeKind::Inside);
        ui.painter().rect_stroke(area, radius, theme.focus(), kind);
    }
    icon.paint(ui, area.left_center() + vec2(20.0, 0.0), SMALL, theme.text);
    let place = pos2(area.left() + 33.0, line_top(ui, &galley, area.center().y));
    ui.painter().galley(place, galley, theme.text);
    let chevron = area.right_center() - vec2(17.0, 0.0);
    Icon::ChevronDown.paint(ui, chevron, CHEVRON, theme.secondary);
    response
}

/// Turns something on the image on and off.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `icon` - The icon.
/// * `name` - What it shows, for the user.
/// * `is_on` - Whether it is on, which a click changes.
pub fn toggle(ui: &mut Ui, icon: Icon, name: &str, is_on: &mut bool) {
    let theme = Theme::of(ui);
    let (area, response) = ui.allocate_exact_size(vec2(33.0, PILL_HEIGHT), Sense::click());
    if response.clicked() {
        *is_on = !*is_on;
    }
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, *is_on, name));
    pill(ui, area, theme.panel);
    let ink = match (*is_on, response.hovered()) {
        (true, _) => {
            pill(ui, area.shrink(2.0), theme.selection);
            theme.on_selection
        }
        (false, true) => {
            pill(ui, area.shrink(2.0), theme.button);
            theme.text
        }
        (false, false) => theme.secondary,
    };
    if response.has_focus() {
        let (radius, kind) = (area.height() / 2.0, StrokeKind::Inside);
        ui.painter().rect_stroke(area, radius, theme.focus(), kind);
    }
    icon.paint(ui, area.center(), SMALL, ink);
    response.on_hover_text(name);
}

/// A shape with round ends, behind a control.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `area` - Where to draw it.
/// * `fill` - Its color.
fn pill(ui: &Ui, area: Rect, fill: Color32) {
    ui.painter().rect_filled(area, area.height() / 2.0, fill);
}

/// What the user does with the axes in the corner of the image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    /// Drags them by this distance, in points.
    By(Vec2),
    /// Clicks one, to look along it.
    To(Side),
}

/// The axes of the world, in the corner of the image. They turn the eye, for those who
/// have a single button. Returns how the user turns it.
///
/// The closest axis is drawn last.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `area` - Where the view is in the window.
/// * `projection` - How the view shows the world.
pub fn orientation(ui: &Ui, area: Rect, projection: &Projection) -> Option<Turn> {
    const LENGTH: f32 = 22.0;
    const SIDES: [Side; 3] = [Side::Right, Side::Top, Side::Front];
    let center = area.right_top() + vec2(-44.0, 45.0);
    let place = Rect::from_center_size(center, Vec2::splat(LENGTH * 2.0 + 20.0));
    let id = ui.scope_id().with("orientation");
    let response = ui.interact(place, id, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, tr("Turn the view")));
    if response.hovered() || response.dragged() {
        let color = Theme::of(ui).panel.gamma_multiply(0.7);
        ui.painter()
            .circle_filled(center, place.width() / 2.0, color);
    }
    let axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| projection.direction(axis));
    let mut order = [0, 1, 2];
    order.sort_by(|a, b| axes[*a].z.total_cmp(&axes[*b].z));
    let mut clicked = None;
    for axis in order {
        let color = view::AXES[axis];
        let end = center + vec2(axes[axis].x, -axes[axis].y) * LENGTH;
        let painter = ui.painter();
        painter.line_segment([center, end], (2.0, color));
        painter.circle_filled(end, 8.0, color);
        let letter = ["X", "Y", "Z"][axis];
        let font = semibold(10.0);
        let area = Rect::from_center_size(end, vec2(16.0, 16.0));
        line_text(ui, area, letter, font, view::ON_AXIS, Align2::CENTER_CENTER);
        let pointer = response.interact_pointer_pos();
        if response.clicked() && pointer.is_some_and(|it| it.distance(end) <= 9.0) {
            clicked = Some(Turn::To(SIDES[axis]));
        }
    }
    let dragged = response.dragged().then(|| Turn::By(response.drag_delta()));
    response.on_hover_text(tr(
        "Drag to turn the view, click an axis to look from there",
    ));
    clicked.or(dragged)
}

/// The lines that the components of an entity ask for.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the panel can read and change.
/// * `projection` - How the view shows the world.
/// * `entity` - The entity.
pub fn outlines(ui: &Ui, ctx: &mut PanelContext, projection: &Projection, entity: Entity) {
    let color = view::SELECTION.gamma_multiply(0.7);
    for component in ctx.world.components_of(entity) {
        let look = ctx.looks.get(component);
        let outline = look.and_then(|look| look.outline);
        let is_enabled = ctx.world.is_enabled(entity, component) == Some(true);
        let Some(outline) = outline.filter(|_| is_enabled) else {
            continue;
        };
        let lines = lines_of(ui, ctx, outline, entity).into_iter();
        let segments = lines.flat_map(|points| {
            let ends = points.windows(2).map(|ends| [ends[0], ends[1]]);
            ends.map(|ends| ends.map(Vec3::from)).collect::<Vec<_>>()
        });
        let segments = segments.filter_map(|ends| projection.line(ends));
        let shapes = segments.map(|ends| Shape::line_segment(ends, (1.0, color)));
        ui.painter().extend(shapes);
    }
}

/// Calls the code of another plugin, for the lines of an entity. If it fails, it is not
/// called again: that would stop the whole view.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the panel can read and change.
/// * `outline` - The code.
/// * `entity` - The entity.
fn lines_of(
    ui: &Ui,
    ctx: &mut PanelContext,
    outline: Outline,
    entity: Entity,
) -> Vec<Vec<[f32; 3]>> {
    let id = Id::unique(("failed outline", outline as usize));
    if ui.data(|data| data.get_temp::<bool>(id)).is_some() {
        return Vec::new();
    }
    let world = ctx.world;
    catch_panic(|| outline(world, entity)).unwrap_or_else(|error| {
        ui.data_mut(|data| data.insert_temp(id, true));
        let text = tr_with(
            "A gizmo of the 3D view stopped: {error}",
            &[("error", &error)],
        );
        ctx.messages.add(Level::Error, "extension", text);
        Vec::new()
    })
}

/// Shows the name of an entity above it, in the view. The mouse is on this entity, or on
/// its row in the hierarchy.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `area` - Where the view is in the window.
/// * `ctx` - What the panel can read and change.
/// * `projection` - How the view shows the world.
/// * `entity` - The entity.
pub fn name_tag(ui: &Ui, area: Rect, ctx: &PanelContext, projection: &Projection, entity: Entity) {
    let Some(top) = top_of(ctx, projection, entity) else {
        return;
    };
    let theme = Theme::of(ui);
    let name = name(ctx.world, entity);
    let galley = ui
        .painter()
        .layout_no_wrap(name, semibold(12.0), theme.text);
    let space = vec2(galley.size().x + 40.0, size::ROW);
    let mut place = Rect::from_center_size(top - vec2(0.0, 18.0), space);
    let allowed = area.shrink(8.0);
    let missing = (allowed.min - place.min).max(vec2(0.0, 0.0));
    place = place.translate(missing);
    let excess = (place.max - allowed.max).max(vec2(0.0, 0.0));
    place = place.translate(-excess);
    pill(ui, place, theme.panel);
    let icon = ctx.looks.icon(ctx.world, entity);
    icon.paint(ui, place.left_center() + vec2(18.0, 0.0), SMALL, theme.text);
    let text = pos2(place.left() + 30.0, line_top(ui, &galley, place.center().y));
    ui.painter().galley(text, galley, theme.text);
}

/// Where the top of an entity is on the screen. `None` if it has no [`bounds`], or if it is
/// behind the eye.
///
/// # Arguments
///
/// * `ctx` - What the panel can read and change.
/// * `projection` - How the view shows the world.
/// * `entity` - The entity.
fn top_of(ctx: &PanelContext, projection: &Projection, entity: Entity) -> Option<Pos2> {
    let (center, radius) = bounds(ctx.world, ctx.extensions, entity)?;
    projection.point(center + Vec3::Y * radius * 0.6)
}

/// What the user can do when the image could not be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repair {
    Restart,
    CopyReport,
}

/// Shows why the view cannot be drawn, over the last image. The rest of the editor
/// still works. Returns what the user asks for.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `area` - Where the view is in the window.
/// * `errors` - What went wrong.
pub fn error_card(ui: &mut Ui, area: Rect, errors: &[String]) -> Option<Repair> {
    let theme = Theme::of(ui);
    ui.painter()
        .rect_filled(area, f32::from(size::PANEL_RADIUS), view::VEIL);
    let width = (area.width() - 24.0).min(440.0);
    let report = errors.join("\n");
    let lines = report.lines().count().min(10) as f32;
    let height = (area.height() - 24.0).min(186.0 + 14.0 * lines);
    let card = Rect::from_center_size(area.center(), vec2(width, height));
    let line = (1.0, theme.error);
    ui.painter()
        .rect(card, 16.0, theme.panel, line, StrokeKind::Inside);
    let inside = card - Margin::symmetric(24, 18);
    let mut ui = ui.new_child(UiBuilder::new().max_rect(inside));
    let (title, _) = ui.allocate_exact_size(vec2(inside.width(), 26.0), Sense::hover());
    let icon = title.left_center() + vec2(9.0, 0.0);
    Icon::Error.paint(&ui, icon, 18.0, theme.error);
    let text = title.with_min_x(title.left() + 28.0);
    let align = Align2::LEFT_CENTER;
    line_text(
        &ui,
        text,
        tr("The rendering stopped"),
        semibold(13.0),
        theme.text,
        align,
    );
    let help = tr(
        "The image is the last one that was drawn. The scene can still be changed and nothing is lost.",
    );
    let help = RichText::new(help).font(FontId::proportional(12.0));
    ui.label(help.color(theme.secondary));
    ui.add_space(8.0);
    let room = ui.available_height() - size::FIELD - 14.0;
    error_details(&mut ui, &report, room.max(32.0));
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let restart = Button::new(tr("Restart the rendering")).icon(Icon::Restart);
        let restart = restart.kind(ButtonKind::Main).show(ui).clicked();
        let copy = Button::new(tr("Copy the report")).show(ui).clicked();
        let restart = restart.then_some(Repair::Restart);
        restart.or(copy.then_some(Repair::CopyReport))
    })
    .inner
}

/// Tells how to see the game, for a scene without a camera.
///
/// # Arguments
///
/// * `ui` - The view.
pub fn no_camera(ui: &mut Ui) {
    let help = tr("Add a Camera component to an object to see the scene as in the game.");
    empty_state(ui, Icon::Camera, tr("No camera"), help);
}
