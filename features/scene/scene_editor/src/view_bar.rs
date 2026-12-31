//! The row over the view: what the user can do on the left, and how they see the scene on the right.

use crate::orbit::Side;
use crate::picking::{all_drawn, bounds_of_all};
use crate::viewport::{SceneView, in_order};
use editor_api::egui::scroll_area::ScrollBarVisibility;
use editor_api::egui::{Align, Frame, Key, Layout, Rect, ScrollArea, Sense, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{
    Entry, Icon, Theme, menu, menu_at_pointer, menu_that_stays, tool_toggle, tr,
};
use editor_api::{GameState, PanelContext};
use engine_api::ecs::Entity;
use scene_editor_types::{
    FOCUS, RENDER, ViewBar, ViewButton, ViewButtons, ViewDisplays, ViewMode, ViewModeUse,
    ViewModes, ViewOverlays, view_list, view_menu,
};
use scene_render_types::camera_viewpoint;
use std::collections::HashSet;

/// Shows the whole scene.
pub const FRAME_ALL: Key = Key::Home;

/// The way to draw of the project.
const PROJECT_MODE: &str = "Lit";

/// The height of the row.
const HEIGHT: f32 = 32.0;

/// A way to draw, in the list.
#[derive(Clone, Copy)]
struct ModeLine {
    label: &'static str,
    usage: ViewModeUse,
    icon: Icon,
}

impl ModeLine {
    const PROJECT: Self = Self {
        label: PROJECT_MODE,
        usage: ViewModeUse::Work,
        icon: Icon::Sun,
    };

    /// The line of a way to draw that a plugin brings.
    ///
    /// # Arguments
    ///
    /// * `mode` - The way to draw.
    fn of(mode: &ViewMode) -> Self {
        Self {
            label: mode.label,
            usage: mode.usage,
            icon: mode.icon,
        }
    }
}

/// What the user can choose to see the scene.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Camera {
    Perspective,
    /// Without perspective, from anywhere or from a side.
    Plan(Option<Side>),
    /// The one of the scene.
    Game,
}

impl Camera {
    fn label(self) -> &'static str {
        match self {
            Self::Perspective => tr("Perspective"),
            Self::Plan(None) => tr("Orthographic"),
            Self::Plan(Some(side)) => side.label(),
            Self::Game => tr("Camera of the game"),
        }
    }
}

impl SceneView {
    /// Goes to where some objects are seen whole.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `objects` - The objects.
    pub fn frame(&mut self, ctx: &PanelContext, objects: &[Entity]) {
        if let Some((center, radius)) = bounds_of_all(ctx.world, ctx.extensions, objects) {
            self.orbit.focus(center, radius);
        }
    }

    /// The same as [`frame`](Self::frame), which also leaves the camera of the scene if something is seen.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `objects` - The objects.
    fn go_to(&mut self, ctx: &PanelContext, objects: &[Entity]) {
        let is_seen = bounds_of_all(ctx.world, ctx.extensions, objects).is_some();
        if self.uses_scene_camera
            && is_seen
            && let Some(eye) = camera_viewpoint(&ctx.world.query())
        {
            self.orbit.start_from(&eye);
            self.uses_scene_camera = false;
        }
        self.frame(ctx, objects);
    }

    /// The row over the image. Its left part scrolls when the view is narrow.
    ///
    /// The lists for what goes over the image and for what to do are only there when the game is
    /// stopped, since nothing goes over the image during the game.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `area` - Where the view is in the window.
    /// * `ctx` - What the panel can read and change.
    pub fn controls(&mut self, ui: &mut Ui, area: Rect, ctx: &mut PanelContext) {
        const MARGIN: f32 = 8.0;
        let space = vec2(area.width() - 2.0 * MARGIN - ViewBar::AXES, HEIGHT);
        let place = Rect::from_min_size(area.min + vec2(MARGIN, MARGIN), space);
        let layout = Layout::right_to_left(Align::Center);
        let mut right = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
        let used = pill(&mut right, |ui| self.ways_to_see(ui, ctx, area.width()));
        let place = place.with_max_x(used.left() - MARGIN);
        let layout = Layout::left_to_right(Align::Center);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
        ui.style_mut().always_scroll_the_only_direction = true;
        let row = ScrollArea::horizontal().scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden);
        let row = row.show(&mut ui, |ui| {
            pill(ui, |ui| {
                self.view_menu(ui, ctx);
                if ctx.game == GameState::Stopped {
                    plugin_buttons(ui, ctx, false);
                }
            });
        });
        let is_cut = row.content_size.x > row.inner_rect.width();
        self.row = is_cut.then_some(row.inner_rect);
    }

    /// The buttons on the right, from the last one: the ways to draw, then what goes over the image.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw them, from right to left.
    /// * `ctx` - What the panel can read and change.
    /// * `width` - The one of the view.
    fn ways_to_see(&mut self, ui: &mut Ui, ctx: &mut PanelContext, width: f32) {
        const WIDE: f32 = 640.0;
        let modes = modes(ctx);
        if modes.len() > 1 {
            self.mode_menu(ui, &modes);
        }
        if width > WIDE {
            self.mode_buttons(ui, &modes);
        }
        if ctx.game == GameState::Stopped {
            let (area, _) = ui.allocate_exact_size(vec2(9.0, 18.0), Sense::hover());
            let line = (1.0, Theme::of(ui).line);
            ui.painter().vline(area.center().x, area.y_range(), line);
            self.display_menu(ui, ctx);
            plugin_buttons(ui, ctx, true);
        }
    }

    /// A button for each way to draw that is for work.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw them, from right to left.
    /// * `modes` - All the ways to draw.
    fn mode_buttons(&mut self, ui: &mut Ui, modes: &[ModeLine]) {
        let shown = self.shown_mode(modes);
        let work = modes.iter().filter(|mode| mode.usage == ViewModeUse::Work);
        for mode in work.rev() {
            let name = tr(mode.label);
            let button = tool_toggle(ui, mode.icon, name, mode.label == shown);
            if button.on_hover_text(name).clicked() {
                self.draw_with(mode.label);
            }
        }
    }

    /// Draws the scene in a way from now on.
    ///
    /// # Arguments
    ///
    /// * `label` - The label of the way.
    fn draw_with(&mut self, label: &str) {
        self.mode = (label != PROJECT_MODE).then(|| label.to_owned());
    }

    /// The list of what changes where the scene is seen from: what to look at, and the cameras.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `ctx` - What the panel can read and change.
    fn view_menu(&mut self, ui: &mut Ui, ctx: &PanelContext) {
        let current = self.camera();
        let button = view_menu(ui, tr("Viewpoint"), current.label());
        menu(&button, |ui| {
            let selected = ctx.selection.entities();
            let keys = FOCUS[0].symbol_or_name();
            let entry = Entry::new(tr("Look at the selection")).shortcut(keys);
            if entry.enabled(!selected.is_empty()).show(ui).clicked() {
                self.go_to(ctx, selected);
            }
            let entry = Entry::new(tr("Look at everything")).shortcut(FRAME_ALL.name());
            if entry.show(ui).clicked() {
                self.go_to(ctx, &all_drawn(ctx.world));
            }
            Entry::separator(ui);
            self.camera_entries(ui, &[Camera::Perspective, Camera::Plan(None)]);
            Entry::separator(ui);
            self.camera_entries(ui, &Side::ALL.map(|side| Camera::Plan(Some(side))));
            Entry::separator(ui);
            self.camera_entries(ui, &[Camera::Game]);
        });
    }

    /// Entries that go to a camera.
    ///
    /// # Arguments
    ///
    /// * `ui` - The list.
    /// * `cameras` - The cameras.
    fn camera_entries(&mut self, ui: &mut Ui, cameras: &[Camera]) {
        let current = self.camera();
        for camera in cameras {
            let entry = Entry::new(camera.label()).checked(*camera == current);
            if entry.show(ui).clicked() {
                self.use_camera(*camera);
            }
        }
    }

    fn camera(&self) -> Camera {
        match (self.uses_scene_camera, self.orbit.is_orthographic) {
            (true, _) => Camera::Game,
            (false, true) => Camera::Plan(self.orbit.side()),
            (false, false) => Camera::Perspective,
        }
    }

    /// Goes to a camera.
    ///
    /// # Arguments
    ///
    /// * `camera` - The camera.
    fn use_camera(&mut self, camera: Camera) {
        self.uses_scene_camera = camera == Camera::Game;
        match camera {
            Camera::Game => {}
            Camera::Perspective => self.orbit.is_orthographic = false,
            Camera::Plan(None) => self.orbit.is_orthographic = true,
            Camera::Plan(Some(side)) => self.orbit.look_from(side),
        }
    }

    /// The list of all the ways to draw.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `modes` - All the ways to draw.
    fn mode_menu(&mut self, ui: &mut Ui, modes: &[ModeLine]) {
        let button = view_list(ui, None, tr("Render"), tr(self.shown_mode(modes)));
        let button = button.on_hover_text(RENDER.symbol_or_name());
        menu(&button, |ui| self.mode_lines(ui, modes));
    }

    /// The same list under the mouse, for its key.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `opens` - Whether to open it now.
    /// * `ctx` - What the panel can read and change.
    pub fn mode_menu_at_pointer(&mut self, ui: &Ui, opens: bool, ctx: &PanelContext) {
        let modes = modes(ctx);
        let opens = opens && modes.len() > 1;
        let id = ui.scope_id().with("ways to draw");
        menu_at_pointer(ui, id, opens, |ui| self.mode_lines(ui, &modes));
    }

    /// The label of the current way to draw.
    ///
    /// # Arguments
    ///
    /// * `modes` - All the ways to draw.
    fn shown_mode(&self, modes: &[ModeLine]) -> &'static str {
        let is_current = |mode: &&ModeLine| self.mode.as_deref() == Some(mode.label);
        let shown = modes.iter().find(is_current);
        shown.map_or(PROJECT_MODE, |mode| mode.label)
    }

    /// The ways to draw, with a line between each use.
    ///
    /// # Arguments
    ///
    /// * `ui` - The list.
    /// * `modes` - All the ways to draw.
    fn mode_lines(&mut self, ui: &mut Ui, modes: &[ModeLine]) {
        let shown = self.shown_mode(modes);
        self.mode_entries(ui, modes, ViewModeUse::Work, shown);
        Entry::separator(ui);
        self.mode_entries(ui, modes, ViewModeUse::Check, shown);
    }

    /// The ways to draw for the same use.
    ///
    /// # Arguments
    ///
    /// * `ui` - The list.
    /// * `modes` - All the ways to draw.
    /// * `usage` - The use.
    /// * `shown` - The label of the current one.
    fn mode_entries(&mut self, ui: &mut Ui, modes: &[ModeLine], usage: ViewModeUse, shown: &str) {
        for mode in modes.iter().filter(|mode| mode.usage == usage) {
            let entry = Entry::new(tr(mode.label));
            if entry.checked(mode.label == shown).show(ui).clicked() {
                self.draw_with(mode.label);
            }
        }
    }

    /// The list of what goes over the image. Several overlays with the same name have a single
    /// entry.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `ctx` - What the panel can read and change.
    fn display_menu(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let button = view_list(ui, Some(Icon::Visible), tr("Display"), "");
        menu_that_stays(&button, |ui| {
            let overlays = ctx.extensions.get::<ViewOverlays>();
            let overlays = overlays.filter_map(|it| it.call(|it| (it.label, it.is_shown_at_first)));
            let mut seen = HashSet::new();
            for (label, at_first) in overlays.filter(|(label, _)| seen.insert(*label)) {
                let is_shown = at_first != self.switched.contains(label);
                let is_clicked = Entry::new(tr(label)).toggle(is_shown).show(ui).clicked();
                if is_clicked && !self.switched.remove(label) {
                    self.switched.insert(label.to_owned());
                }
            }
            let marks = Entry::new(tr("Gizmos")).toggle(self.shows_marks);
            self.shows_marks ^= marks.show(ui).clicked();
            let displays = ctx.extensions.get::<ViewDisplays>();
            for entries in in_order(ctx, displays, |it| (it.workspace(), it.order())) {
                entries.call(|entries| entries.ui(ui, ctx));
            }
        });
    }
}

/// Draws buttons on a single background. Returns where it is.
///
/// # Arguments
///
/// * `ui` - Where to draw them.
/// * `content` - Draws the buttons.
fn pill(ui: &mut Ui, content: impl FnOnce(&mut Ui)) -> Rect {
    const PADDING: i8 = 2;
    let fill = Theme::of(ui).panel;
    let frame = Frame::new().fill(fill).corner_radius(HEIGHT / 2.0);
    let shown = frame.inner_margin(PADDING).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        content(ui);
    });
    shown.response.rect
}

/// The buttons that plugins put over the view.
///
/// # Arguments
///
/// * `ui` - Where to draw them.
/// * `ctx` - What they can read and change.
/// * `are_for_sight` - Those that change how the user sees the scene, or the others.
fn plugin_buttons(ui: &mut Ui, ctx: &mut PanelContext, are_for_sight: bool) {
    let is_there = |button: &dyn ViewButton| button.is_for_sight() == are_for_sight;
    let buttons = ctx.extensions.get::<ViewButtons>();
    let buttons = buttons.filter(|button| button.call(is_there) == Some(true));
    for button in in_order(ctx, buttons, |it| (it.workspace(), it.order())) {
        button.call(|button| button.ui(ui, ctx));
    }
}

/// Every way to draw, with the one of the project.
///
/// # Arguments
///
/// * `ctx` - What the panel can read.
fn modes(ctx: &PanelContext) -> Vec<ModeLine> {
    let modes = ctx.extensions.get::<ViewModes>();
    let modes = modes.filter_map(|mode| mode.call(ModeLine::of));
    modes.chain([ModeLine::PROJECT]).collect()
}
