//! The menu bar and the toolbar.

use crate::Editor;
use crate::menus::{Choice, Line, Menu, SAVE};
use editor_api::egui::scroll_area::{ScrollBarVisibility, ScrollSource};
use editor_api::egui::text::{LayoutJob, TextFormat, TextWrapping};
use editor_api::egui::{
    Align, Context, FontId, Layout, Popup, Rect, Response, Role, ScrollArea, Sense, Ui, UiBuilder,
    WidgetInfo, pos2, vec2,
};
use editor_api::ui_kit::{
    Button, ButtonKind, Entry, Icon, TOOL_BUTTON, Theme, line_top, menu, shortcut_text, size,
    tool_button, tr, tr_with,
};
use editor_api::{FooterPart, FooterParts, GameState, ToolbarPart, ToolbarParts};

/// Between the buttons of a bar.
const SPACING: f32 = 2.0;
/// Between the buttons of the game and the others.
const GAP: f32 = 16.0;

impl Editor {
    /// The bar at the top of the window: the menus, and the name of the scene.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `area` - Where the bar is.
    pub(crate) fn menu_bar(&mut self, ui: &mut Ui, area: Rect) {
        self.draw_title(ui, area);
        if !self.has_system_menu {
            self.window_menus(ui, area.with_min_x(area.left() + 8.0));
        }
    }

    /// The menus, for the systems that have no bar for them.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `area` - Where the bar is.
    fn window_menus(&mut self, ui: &mut Ui, area: Rect) {
        let mut bar = row(ui, area, Align::Min);
        let buttons: Vec<_> = self
            .menus()
            .into_iter()
            .map(|menu| (menu_button(&mut bar, menu.title), menu))
            .collect();
        follow_mouse(&buttons);
        for (button, menu) in buttons {
            if let Some(choice) = show_menu(&button, menu) {
                self.choose(ui.ctx(), choice);
            }
        }
    }

    /// Name of the project and of the scene, at the end of the bar.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `area` - Where the bar is.
    fn draw_title(&self, ui: &Ui, area: Rect) {
        let theme = Theme::of(ui);
        let mut title = LayoutJob::default();
        let mut add = |text: &str, color| {
            title.append(
                text,
                0.0,
                TextFormat::simple(FontId::proportional(12.0), color),
            );
        };
        add(&format!("{} / ", self.project), theme.muted);
        add(self.scene_name(), theme.text);
        if self.is_changed() {
            add(tr(" (changed)"), theme.muted);
        }
        title.wrap = TextWrapping::truncate_at_width(area.width() / 4.0);
        let galley = ui.painter().layout_job(title);
        let left = area.right() - 18.0 - galley.size().x;
        let place = pos2(left, line_top(ui, &galley, area.center().y));
        ui.painter().galley(place, galley, theme.text);
    }

    /// The bar with the workspace, the tools, the game and the changes.
    ///
    /// The buttons of the game are hidden in a workspace that has its own, unless a game
    /// runs, so that it can always be stopped.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `area` - Where the bar is.
    pub(crate) fn toolbar(&mut self, ui: &mut Ui, area: Rect) {
        let theme = Theme::of(ui);
        ui.painter()
            .rect_filled(area, area.height() / 2.0, theme.panel);
        let start = self.change_buttons(ui, area) - GAP;
        let has_game = self.game_state() != GameState::Stopped || !self.workspace().has_own_play;
        let game = if has_game {
            self.game_width(ui) + GAP
        } else {
            0.0
        };
        let parts = area.with_min_x(area.left() + 9.0);
        let end = self.toolbar_parts(ui, parts.with_max_x(start - game));
        if has_game {
            self.game_buttons(ui, area, [end + GAP, start]);
        }
    }

    /// The buttons at the end of the toolbar: the theme, and what is done with the changes. Returns where they
    /// start.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `area` - Where the bar is.
    fn change_buttons(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        let mut right = row(ui, area.with_max_x(area.right() - 9.0), Align::Max);
        let undo = self.next_undo().map(str::to_owned);
        let redo = self.history.next_redo().map(str::to_owned);
        let mut choice = None;
        for (change, icon, name, action) in [
            (redo, Icon::Redo, tr("Redo"), Choice::Redo),
            (undo, Icon::Undo, tr("Undo"), Choice::Undo),
        ] {
            let help = change
                .as_ref()
                .map(|change| tr_with("{name}: {change}", &[("name", &name), ("change", change)]));
            let button = tool_button(&mut right, icon, name, change.is_some());
            let button = button.on_hover_text(help.as_deref().unwrap_or(name));
            choice = choice.or(button.clicked().then_some(action));
        }
        let can_save = self.can_save();
        let help = tr_with(
            "Save the scene ({shortcut})",
            &[("shortcut", &shortcut_text(ui, &SAVE))],
        );
        let save = tool_button(&mut right, Icon::Save, tr("Save the scene"), can_save);
        choice = choice.or(save
            .on_hover_text(help)
            .clicked()
            .then_some(Choice::SaveScene));
        separator(&mut right);
        let (icon, name) = match self.preferences.is_dark {
            true => (Icon::Sun, tr("Use the light theme")),
            false => (Icon::Moon, tr("Use the dark theme")),
        };
        let button = tool_button(&mut right, icon, name, true).on_hover_text(name);
        let switch = Choice::DarkTheme(!self.preferences.is_dark);
        choice = choice.or(button.clicked().then_some(switch));
        if let Some(choice) = choice {
            self.choose_from_toolbar(ui.ctx(), choice);
        }
        right.min_rect().left()
    }

    /// Does what the user clicked in the toolbar. It is drawn before the text that the
    /// user was writing, which has to change the scene first.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `choice` - What they clicked.
    pub(crate) fn choose_from_toolbar(&mut self, ctx: &Context, choice: Choice) {
        match ctx.text_edit_focused() {
            true => self.choose_after_text(ctx, choice),
            false => self.choose(ctx, choice),
        }
    }

    /// The button that starts or stops the game, with what it does.
    fn start_button(&self) -> (Button<'static>, Choice) {
        let (icon, name, action) = match self.game_state() {
            GameState::Stopped => (Icon::Play, tr("Play"), Choice::StartGame),
            _ => (Icon::Stop, tr("Stop"), Choice::StopGame),
        };
        let button = Button::new(name).icon(icon);
        (button.kind(ButtonKind::Main).large(), action)
    }

    /// The width of the buttons of the game.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    fn game_width(&self, ui: &Ui) -> f32 {
        let others = match self.game_state() {
            GameState::Stopped => 0.0,
            _ => 2.0 * (TOOL_BUTTON.x + SPACING),
        };
        self.start_button().0.width(ui) + others
    }

    /// Starts and stops the game, in the middle of the toolbar, or further if what plugins add needs the room.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `area` - Where the bar is.
    /// * `room` - Where the buttons can start and end.
    fn game_buttons(&mut self, ui: &mut Ui, area: Rect, room: [f32; 2]) {
        let state = self.game_state();
        let (start, action) = self.start_button();
        let width = self.game_width(ui);
        let left = (area.center().x - width / 2.0).max(room[0]);
        let left = left.min(room[1] - width);
        let mut row = row(ui, area.with_min_x(left), Align::Min);
        let is_paused = state == GameState::Paused;
        let (icon, name) = match is_paused {
            true => (Icon::Play, tr("Resume")),
            false => (Icon::Pause, tr("Pause")),
        };
        let start = start.show(&mut row).clicked().then_some(action);
        if state == GameState::Stopped {
            if let Some(choice) = start {
                self.choose_from_toolbar(ui.ctx(), choice);
            }
            return;
        }
        let pause = tool_button(&mut row, icon, name, true).on_hover_text(name);
        let pause = pause.clicked().then_some(Choice::PauseGame(!is_paused));
        let name = tr("Next frame");
        let step = tool_button(&mut row, Icon::NextFrame, name, true);
        let step = step.on_hover_text(name).clicked();
        let choice = start.or(pause).or(step.then_some(Choice::StepGame));
        if let Some(choice) = choice {
            self.choose_from_toolbar(ui.ctx(), choice);
        }
    }
}

impl Editor {
    /// The workspace, then what the plugins add for it. One that panics is not shown anymore. Returns where they end.
    ///
    /// The mouse wheel scrolls those that do not fit.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `area` - Where the bar is.
    fn toolbar_parts(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        let mut row = row(ui, area, Align::Min);
        self.workspace_button(&mut row);
        let workspace = self.workspace();
        let window = ui.ctx().clone();
        let result = self.with_actions(&window, |ctx| {
            let parts = ctx.extensions.get::<ToolbarParts>();
            let is_here = |part: &dyn ToolbarPart| workspace.uses(part.workspace());
            let parts = parts.filter(|part| part.call(is_here) == Some(true));
            let mut parts: Vec<_> = parts.collect();
            parts.sort_by_key(|part| part.call(|part| part.order()));
            let scroll = ScrollArea::horizontal().scroll_source(ScrollSource::MOUSE_WHEEL);
            let scroll = scroll.scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden);
            scroll.show(&mut row, |row| {
                let mut separated = f32::NEG_INFINITY;
                for part in parts {
                    let is_alone = part.call(|part| part.follows_others()) != Some(true);
                    if is_alone && row.min_rect().right() > separated {
                        separator(row);
                        separated = row.min_rect().right();
                    }
                    part.call(|part| part.ui(row, ctx));
                }
            });
        });
        if let Err(error) = result {
            self.report("extension", error);
        }
        row.min_rect().right()
    }

    /// Whether the workspace writes something at the bottom of the window.
    pub(crate) fn has_footer(&self) -> bool {
        let workspace = self.workspace();
        let is_here = |part: &dyn FooterPart| workspace.uses(part.workspace());
        let mut parts = self.panels.extensions().get::<FooterParts>();
        parts.any(|part| part.call(is_here) == Some(true))
    }

    /// The line at the bottom of the window.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `area` - Where the line is.
    pub(crate) fn footer(&mut self, ui: &mut Ui, area: Rect) {
        const MARGIN: f32 = 14.0;
        let mut row = row(ui, area.shrink2(vec2(MARGIN, 0.0)), Align::Min);
        let workspace = self.workspace();
        let is_here = |part: &dyn FooterPart| workspace.uses(part.workspace());
        let window = ui.ctx().clone();
        let result = self.with_actions(&window, |ctx| {
            let parts = ctx.extensions.get::<FooterParts>();
            for part in parts.filter(|part| part.call(is_here) == Some(true)) {
                part.call(|part| part.ui(&mut row, ctx));
            }
        });
        if let Err(error) = result {
            self.report("extension", error);
        }
    }
}

/// Part of the window where controls follow each other, from one of its sides.
///
/// # Arguments
///
/// * `ui` - Where to put it.
/// * `area` - Where the controls go.
/// * `side` - The side that they start from.
fn row(ui: &mut Ui, area: Rect, side: Align) -> Ui {
    let layout = match side {
        Align::Max => Layout::right_to_left(Align::Center),
        _ => Layout::left_to_right(Align::Center),
    };
    let mut row = ui.new_child(UiBuilder::new().max_rect(area).layout(layout));
    row.spacing_mut().item_spacing.x = SPACING;
    row
}

/// A line between two groups of controls.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
fn separator(ui: &mut Ui) {
    let (area, _) = ui.allocate_exact_size(vec2(13.0, 18.0), Sense::hover());
    let line = Rect::from_center_size(area.center(), vec2(1.0, 18.0));
    ui.painter().rect_filled(line, 0.0, Theme::of(ui).line);
}

/// A button that opens a menu.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `title` - What it says.
fn menu_button(ui: &mut Ui, title: &str) -> Response {
    let theme = Theme::of(ui);
    let font = FontId::proportional(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(title.to_owned(), font, theme.text);
    let space = vec2(galley.size().x + 18.0, size::ROW);
    let (area, button) = ui.allocate_exact_size(space, Sense::click());
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
    if button.hovered() || Popup::is_id_open(ui.ctx(), Popup::default_response_id(&button)) {
        let radius = area.height() / 2.0;
        ui.painter().rect_filled(area, radius, theme.button);
    }
    let left = area.center().x - galley.size().x / 2.0;
    let place = pos2(left, line_top(ui, &galley, area.center().y));
    ui.painter().galley(place, galley, theme.text);
    button
}

/// Once a menu is open, the mouse only has to go over another one.
///
/// # Arguments
///
/// * `buttons` - The buttons of the menus.
fn follow_mouse(buttons: &[(Response, Menu)]) {
    let id = |button: &Response| Popup::default_response_id(button);
    let is_open = |button: &Response| Popup::is_id_open(&button.ctx, id(button));
    let hovered = buttons.iter().find(|(button, _)| button.hovered());
    let is_any_open = buttons.iter().any(|(button, _)| is_open(button));
    if let Some((button, _)) = hovered.filter(|(button, _)| is_any_open && !is_open(button)) {
        Popup::open_id(&button.ctx, id(button));
    }
}

/// Shows a menu while it is open. Returns what the user clicks in it.
///
/// # Arguments
///
/// * `button` - The button that opens it.
/// * `content` - The menu.
fn show_menu(button: &Response, content: Menu) -> Option<Choice> {
    let mut choice = None;
    menu(button, |ui| {
        for line in content.lines {
            let Line::Item(item) = line else {
                Entry::separator(ui);
                continue;
            };
            let mut entry = Entry::new(&item.label)
                .checked(item.is_checked)
                .enabled(item.is_enabled);
            if let Some(icon) = item.icon {
                entry = entry.icon(icon);
            }
            if let Some(shortcut) = &item.shortcut {
                entry = entry.shortcut(shortcut_text(ui, shortcut));
            }
            let mut response = entry.show(ui);
            if !item.problem.is_empty() {
                response = response.on_disabled_hover_text(&item.problem);
            }
            if response.clicked() {
                choice = Some(item.choice);
            }
        }
    });
    choice
}
