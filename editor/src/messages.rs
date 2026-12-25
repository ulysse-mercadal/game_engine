use editor_api::egui::{Align, Align2, Color32, FontId, Layout, Rect, Role, ScrollArea, Sense};
use editor_api::egui::{Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2};
use editor_api::ui_kit::{
    Button, Entry, Icon, SMALL, Theme, badge, context_menu, icon_button, line_text, line_top,
    search, semibold, size, tr,
};
use editor_api::{EditorPlugin, EditorRegistrar, Level, Message, Panel, PanelContext, Place};
use engine_api::Manifest;

/// The panels of the editor itself. They are there even if no plugin can be loaded.
#[derive(Default)]
pub struct EditorPanels;

impl EditorPanels {
    pub const PLUGIN: &str = "editor";
    pub const MESSAGES: &str = "editor.messages";
}

impl EditorPlugin for EditorPanels {
    fn manifest(&self) -> Manifest {
        Manifest::new(Self::PLUGIN, env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        let panel = MessagesPanel::default();
        registrar.panel(Self::MESSAGES, Place::Bottom, panel);
    }
}

/// Everything that happened, the latest first.
#[derive(Default)]
struct MessagesPanel {
    wanted: String,
    /// Levels that are not shown.
    hidden: Vec<Level>,
}

const LEVELS: [Level; 3] = [Level::Error, Level::Warning, Level::Information];
/// Below this width, a message takes several lines.
const NARROW: f32 = 480.0;

impl Panel for MessagesPanel {
    fn title(&self) -> &str {
        "Messages"
    }

    fn icon(&self) -> Icon {
        Icon::Info
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        self.filters(ui, ctx);
        ui.spacing_mut().item_spacing.y = 0.0;
        let is_narrow = ui.available_width() < NARROW;
        let wanted = self.wanted.to_lowercase();
        let shown = ctx.messages.iter().rev().filter(|message| {
            !self.hidden.contains(&message.level) && message.text.to_lowercase().contains(&wanted)
        });
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for message in shown {
                let id = (message.level as u8, &message.source, &message.text);
                ui.push_id(id, |ui| match is_narrow {
                    true => tall_row(ui, message),
                    false => row(ui, message),
                });
            }
        });
    }
}

impl MessagesPanel {
    /// The buttons that hide the messages of a level, and the one that removes them
    /// all.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `ctx` - What the panel can use.
    fn filters(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let (area, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), size::SEARCH), Sense::hover());
        let layout = Layout::left_to_right(Align::Center);
        let mut line = ui.new_child(UiBuilder::new().max_rect(area).layout(layout));
        line.spacing_mut().item_spacing.x = 4.0;
        for level in LEVELS {
            let is_shown = !self.hidden.contains(&level);
            if filter(&mut line, level, ctx.messages.count(level), is_shown) {
                match is_shown {
                    true => self.hidden.push(level),
                    false => self.hidden.retain(|hidden| *hidden != level),
                }
            }
        }
        let left = line.min_rect().right();
        let layout = Layout::right_to_left(Align::Center);
        let mut line = ui.new_child(UiBuilder::new().max_rect(area).layout(layout));
        line.spacing_mut().item_spacing.x = 4.0;
        let is_cleared = match area.width() < NARROW {
            true => icon_button(&mut line, Icon::Delete, tr("Clear")).clicked(),
            false => Button::new(tr("Clear")).show(&mut line).clicked(),
        };
        if is_cleared {
            ctx.messages.clear();
        }
        let room = line
            .available_width()
            .min(line.max_rect().right() - left - 90.0);
        if area.width() >= NARROW {
            line.allocate_ui_with_layout(
                vec2(room.min(220.0), size::SEARCH),
                Layout::top_down(Align::Min),
                |ui| search(ui, tr("Filter the messages"), &mut self.wanted),
            );
        } else {
            search(ui, tr("Filter the messages"), &mut self.wanted);
        }
    }
}

/// The icon, the color and the name of a level.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `level` - How serious the messages are.
fn look(ui: &Ui, level: Level) -> (Icon, Color32, &'static str) {
    let theme = Theme::of(ui);
    match level {
        Level::Error => (Icon::Error, theme.error, tr("Errors")),
        Level::Warning => (Icon::Warning, theme.warning, tr("Warnings")),
        Level::Information => (Icon::Info, theme.secondary, tr("Information")),
    }
}

/// The button that hides the messages of a level. Returns whether it was clicked.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `level` - How serious the messages are.
/// * `count` - How many there are.
/// * `is_shown` - Whether they are shown.
fn filter(ui: &mut Ui, level: Level, count: usize, is_shown: bool) -> bool {
    let theme = Theme::of(ui);
    let (icon, color, name) = look(ui, level);
    let text = count.to_string();
    let font = semibold(12.0);
    let galley =
        ui.painter()
            .layout_no_wrap(text, font, if is_shown { theme.text } else { theme.muted });
    let space = vec2(galley.size().x + 39.0, size::FIELD);
    let (area, response) = ui.allocate_exact_size(space, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, is_shown, name));
    let fill = match (response.hovered(), is_shown) {
        (true, _) => theme.hover,
        (false, true) => theme.button,
        (false, false) => theme.disabled_fill,
    };
    let radius = area.height() / 2.0;
    ui.painter().rect_filled(area, radius, fill);
    if response.has_focus() {
        let kind = editor_api::egui::StrokeKind::Inside;
        ui.painter().rect_stroke(area, radius, theme.focus(), kind);
    }
    let ink = if is_shown { color } else { theme.disabled };
    icon.paint(ui, area.left_center() + vec2(17.0, 0.0), SMALL, ink);
    let place = pos2(area.left() + 28.0, line_top(ui, &galley, area.center().y));
    ui.painter().galley(place, galley, theme.text);
    response.on_hover_text(name).clicked()
}

/// When a message was added, on the clock of the user.
///
/// # Arguments
///
/// * `message` - The message.
fn time(message: &Message) -> String {
    let time = chrono::DateTime::<chrono::Local>::from(message.time);
    time.format("%H:%M:%S").to_string()
}

/// A message on a single line.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `message` - The message.
fn row(ui: &mut Ui, message: &Message) {
    let theme = Theme::of(ui);
    let space = vec2(ui.available_width(), 25.0);
    let (area, response) = ui.allocate_exact_size(space, Sense::click());
    background(ui, area, message.level);
    let numbers = FontId::monospace(11.0);
    let time_area = area.with_min_x(area.left() + 29.0);
    line_text(
        ui,
        time_area,
        &time(message),
        numbers,
        theme.muted,
        Align2::LEFT_CENTER,
    );
    let font = FontId::proportional(12.0);
    let right = area.with_max_x(area.right() - 8.0);
    let align = Align2::RIGHT_CENTER;
    let source = line_text(
        ui,
        right,
        tr(&message.source),
        font.clone(),
        theme.muted,
        align,
    );
    let mut text = area
        .with_min_x(area.left() + 90.0)
        .with_max_x(source.area.left() - 12.0);
    if message.count > 1 {
        let left = pos2(area.right() - 105.0, area.center().y);
        badge(
            ui,
            left,
            &message.count.to_string(),
            theme.text,
            theme.button,
        );
        text.max.x = left.x - 8.0;
    }
    let align = Align2::LEFT_CENTER;
    let shown = line_text(ui, text, &message.text, font, theme.text, align);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &message.text));
    copy_menu(&response, message);
    if shown.is_cut {
        response.on_hover_text(&message.text);
    }
}

/// A message on as many lines as it needs, then where it comes from.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `message` - The message.
fn tall_row(ui: &mut Ui, message: &Message) {
    let theme = Theme::of(ui);
    let badge_space = if message.count > 1 { 36.0 } else { 0.0 };
    let width = ui.available_width() - 38.0 - badge_space;
    let galley = ui.painter().layout(
        message.text.clone(),
        FontId::proportional(12.0),
        theme.text,
        width,
    );
    let height = galley.size().y + 32.0;
    let space = vec2(ui.available_width(), height);
    let (area, response) = ui.allocate_exact_size(space, Sense::click());
    background(ui, area, message.level);
    let place = area.min + vec2(28.0, 7.0);
    let below = place.y + galley.size().y + 2.0;
    ui.painter().galley(place, galley, theme.text);
    let origin = format!("{} {}", time(message), tr(&message.source));
    let origin_area = Rect::from_min_size(pos2(place.x, below), vec2(width, 16.0));
    let font = FontId::monospace(11.0);
    line_text(
        ui,
        origin_area,
        &origin,
        font,
        theme.muted,
        Align2::LEFT_CENTER,
    );
    if message.count > 1 {
        let left = pos2(area.right() - 32.0, area.top() + 15.0);
        badge(
            ui,
            left,
            &message.count.to_string(),
            theme.text,
            theme.button,
        );
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &message.text));
    copy_menu(&response, message);
}

/// What is behind a message, with the icon of its level.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `area` - Where the message is.
/// * `level` - How serious the messages are.
fn background(ui: &Ui, area: Rect, level: Level) {
    let theme = Theme::of(ui);
    let (icon, color, _) = look(ui, level);
    if level == Level::Error {
        let inside = area.shrink2(vec2(0.0, 1.0));
        ui.painter().rect_filled(inside, 12.0, theme.error_fill);
    } else {
        let line = area.with_min_y(area.bottom() - 1.0);
        ui.painter().rect_filled(line, 0.0, theme.thin_line);
    }
    let center = area.min + Vec2::new(14.0, area.height().min(29.0) / 2.0);
    icon.paint(ui, center, SMALL, color);
}

/// The menu of a message, which copies it.
///
/// # Arguments
///
/// * `response` - The line of the message, with what the mouse does on it.
/// * `message` - The message.
fn copy_menu(response: &editor_api::egui::Response, message: &Message) {
    context_menu(response, |ui| {
        let entry = Entry::new(tr("Copy the message"));
        if entry.show(ui).clicked() {
            ui.ctx().copy_text(message.text.clone());
        }
    });
}
