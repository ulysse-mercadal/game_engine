use crate::drop::drop_in_view;
use crate::marks::Marks;
use crate::orbit::{Orbit, Side};
use crate::overlay::{self, Repair, Turn};
use crate::picking::{bounds_of_all, hit, pick};
use crate::tools::{self, Item};
use editor_api::egui::scroll_area::ScrollBarVisibility;
use editor_api::egui::{
    Align, Align2, Area, Frame, Image, Key, Layout, Order, PointerButton, Pos2, Rect, Response,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, vec2,
};
use editor_api::ui_kit::{Entry, Icon, Theme, menu, menu_at_pointer, menu_that_stays, size, tr};
use editor_api::{
    GameState, Panel, PanelContext, Scroll, ViewRequest, Viewpoint, WorldView, is_shortcut_pressed,
};
use engine_api::Extension;
use engine_api::ecs::Entity;
use glam::Vec2;
use scene_editor_types::{
    BoxSide, FOCUS, Projection, RENDER, ToolContext, ToolSettings, ToolView, ViewBar, ViewBox,
    ViewBoxes, ViewButtons, ViewDisplays, ViewMode, ViewModeUse, ViewModes, ViewOverlays,
    view_list,
};
use scene_render_types::{Highlight, camera_viewpoint};
use scene_types::Camera as SceneCamera;
use std::collections::HashSet;

/// The way to draw of the project.
const PROJECT_MODE: &str = "Lit";

/// The scene as it is drawn, seen from a free camera or from the one of the game.
pub struct SceneView {
    orbit: Orbit,
    scroll: Scroll,
    uses_scene_camera: bool,
    /// Label of the way to draw. `None` for the one of the project.
    mode: Option<String>,
    /// Lines around the selected entities, and the axes.
    shows_marks: bool,
    /// Labels of the overlays that the user showed or hid, unlike at first.
    switched: HashSet<String>,
    under: Option<Under>,
    /// Where the row of lists scrolls, when it is too long for the view.
    row: Option<Rect>,
    /// Whether the drag that goes on is for the tool, whatever keys are pressed since.
    is_tool_dragged: bool,
}

/// A way to draw, in the list.
#[derive(Clone, Copy)]
struct ModeLine {
    label: &'static str,
    usage: ViewModeUse,
}

impl ModeLine {
    const PROJECT: Self = Self {
        label: PROJECT_MODE,
        usage: ViewModeUse::Work,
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
        }
    }
}

/// What the user can choose to see the scene.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Camera {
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

/// What is under the mouse, and from where. It takes time to find.
struct Under {
    pointer: Pos2,
    eye: Viewpoint,
    entity: Option<Entity>,
}

impl Default for SceneView {
    fn default() -> Self {
        Self {
            orbit: Orbit::default(),
            scroll: Scroll::default(),
            uses_scene_camera: false,
            mode: None,
            switched: HashSet::new(),
            shows_marks: true,
            under: None,
            row: None,
            is_tool_dragged: false,
        }
    }
}

impl Panel for SceneView {
    fn title(&self) -> &str {
        "Scene"
    }

    fn icon(&self) -> Icon {
        Icon::Mesh
    }

    fn is_full(&self) -> bool {
        true
    }

    /// The view does not move while the game has the focus, since the mouse is for it,
    /// nor while the tool is busy.
    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let space = ui.available_size();
        let response = ui.allocate_response(space, Sense::click_and_drag());
        let tool = tools::current(ctx.extensions, ctx.session, ctx.workspace);
        let tool = tool.as_ref();
        let is_played = ctx.game == GameState::Running && response.has_focus();
        let is_busy = tool.and_then(|tool| tool.call(|tool| tool.is_busy(ctx.session)));
        let is_held = is_busy == Some(true) && ctx.game == GameState::Stopped;
        let is_still = is_played || is_held;
        if self.uses_scene_camera && ctx.game == GameState::Stopped && !is_still {
            self.leave_scene_camera(ui, &response, tool, ctx);
        } else if !self.uses_scene_camera && !is_still {
            self.navigate(ui, &response, tool, ctx);
        }
        let area = response.rect;
        let viewpoint = (!self.uses_scene_camera).then(|| self.orbit.viewpoint());
        let is_free = !is_still && response.contains_pointer();
        let opens = is_free && is_pressed(ui, ctx, tool, RENDER);
        self.mode_menu_at_pointer(ui, opens, ctx);
        let mut request = self.request(ui, area, viewpoint, ctx);
        if let Some(tool) = tool.filter(|_| ctx.game == GameState::Stopped) {
            let view = ToolView {
                world: ctx.world,
                selection: ctx.selection,
                session: ctx.session,
                extensions: ctx.extensions,
            };
            tool.call(|tool| tool.view_settings(&view, &mut request.settings));
        }
        draw(ui, area, request, ctx);
        let eye = viewpoint.or_else(|| camera_viewpoint(&ctx.world.query()));
        match eye {
            Some(eye) if ctx.game == GameState::Stopped => {
                self.show_marks(ui, &response, &eye, tool, ctx);
            }
            Some(_) => play(&response, ctx),
            None => overlay::no_camera(&mut ui.new_child(UiBuilder::new().max_rect(area))),
        }
        self.controls(ui, area, ctx);
        if ctx.game == GameState::Stopped {
            plugin_boxes(ui, area, ctx);
        }
        show_errors(ui, area, ctx);
    }
}

/// What the player sees.
pub struct GameView;

impl Panel for GameView {
    fn title(&self) -> &str {
        "Game"
    }

    fn icon(&self) -> Icon {
        Icon::Play
    }

    fn is_full(&self) -> bool {
        true
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        if camera_viewpoint(&ctx.world.query()).is_none() {
            return overlay::no_camera(ui);
        }
        let area = ui.available_rect_before_wrap();
        let request = ViewRequest::new(pixels(ui, area), None);
        draw(ui, area, request, ctx);
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        play(&response, ctx);
        show_errors(ui, area, ctx);
    }
}

impl SceneView {
    /// Goes from the camera of the scene to the free one once the user moves the view,
    /// from the same place. Moving the view must not move the camera of the game.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `response` - The view, with what the mouse does in it.
    /// * `tool` - The current tool. `None` to select.
    /// * `ctx` - What the panel can read and change.
    fn leave_scene_camera(
        &mut self,
        ui: &Ui,
        response: &Response,
        tool: Option<&Item>,
        ctx: &PanelContext,
    ) {
        let Some(eye) = camera_viewpoint(&ctx.world.query()) else {
            return;
        };
        let free = self.orbit;
        self.orbit.start_from(&eye);
        let start = self.orbit;
        self.navigate(ui, response, tool, ctx);
        self.uses_scene_camera = self.orbit == start;
        if self.uses_scene_camera {
            self.orbit = free;
        }
    }

    /// Moves the eye with the mouse and the keys, except for what the tool uses.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `response` - The view, with what the mouse does in it.
    /// * `tool` - The current tool. `None` to select.
    /// * `ctx` - What the panel can read and change.
    fn navigate(&mut self, ui: &Ui, response: &Response, tool: Option<&Item>, ctx: &PanelContext) {
        let modifiers = ui.input(|input| input.modifiers);
        let (shift, alt) = (modifiers.shift, modifiers.alt);
        let is_used = |tool: &Item, button| {
            tool.call(|tool| tool.uses_drag(button, modifiers, ctx.session)) == Some(true)
        };
        let started = [
            PointerButton::Primary,
            PointerButton::Middle,
            PointerButton::Secondary,
        ];
        let started = started.into_iter();
        let is_started = |button: &PointerButton| {
            ui.input(|input| input.pointer.button_pressed(*button))
                && response.is_pointer_button_down_on()
        };
        for button in started.filter(is_started) {
            self.is_tool_dragged = tool.is_some_and(|tool| is_used(tool, button));
        }
        let is_held = |button| response.dragged_by(button) && !self.is_tool_dragged;
        let moved = in_view(response.drag_delta(), response.rect);
        let is_moving = is_held(PointerButton::Middle)
            || is_held(PointerButton::Secondary)
            || (alt && is_held(PointerButton::Primary));
        if is_moving && shift {
            self.orbit.slide(moved);
        } else if is_moving {
            self.orbit.turn(moved);
        }
        let is_on_row = |row: Rect| ui.rect_contains_pointer(row);
        if response.contains_pointer() && !self.row.is_some_and(is_on_row) {
            let scrolled = ui.input(|input| self.scroll.read(input));
            let fingers = in_view(scrolled.fingers, response.rect);
            match shift {
                true => self.orbit.slide(fingers),
                false => self.orbit.turn(fingers),
            }
            self.orbit.zoom(scrolled.closer);
            let mut keys = FOCUS.into_iter();
            let wants_focus = keys.any(|key| is_pressed(ui, ctx, tool, key));
            let around = || bounds_of_all(ctx.world, ctx.extensions, ctx.selection.entities());
            if let Some((center, radius)) = wants_focus.then(around).flatten() {
                self.orbit.focus(center, radius);
            }
        }
    }

    /// What to draw: the way to draw, what goes over the image, and what stands out.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `area` - Where the view is in the window.
    /// * `viewpoint` - Where the eye is. `None` for the camera of the scene.
    /// * `ctx` - What the panel can read and change.
    fn request(
        &self,
        ui: &Ui,
        area: Rect,
        viewpoint: Option<Viewpoint>,
        ctx: &PanelContext,
    ) -> ViewRequest {
        let mut request = ViewRequest::new(pixels(ui, area), viewpoint);
        let modes = ctx.extensions.get::<ViewModes>();
        let mut modes = modes.filter_map(|mode| mode.call(|it| (it.label, it.pipeline.clone())));
        let current = modes.find(|(label, _)| self.mode.as_deref() == Some(*label));
        request.pipeline = current.map(|(_, pipeline)| pipeline);
        let overlays = ctx.extensions.get::<ViewOverlays>();
        let overlays = overlays.filter_map(|it| {
            it.call(|it| {
                let is_shown = it.is_shown_at_first != self.switched.contains(it.label);
                is_shown.then(|| it.pipeline.clone())
            })
        });
        let is_editing = ctx.game == GameState::Stopped;
        let shown = overlays.flatten().filter(|_| is_editing);
        request.overlays = shown.collect();
        let is_alive = |entity: &Entity| ctx.world.is_alive(*entity);
        request.settings.insert(Highlight {
            selected: ctx.selection.entities().to_vec(),
            hovered: ctx.selection.hovered().filter(is_alive),
            without: None,
        });
        request
    }

    /// The row of lists at the top left of the image. It scrolls when the view is narrow.
    ///
    /// The lists for what goes over the image and for what to do are only there when the game is
    /// stopped, since nothing goes over the image during the game.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `area` - Where the view is in the window.
    /// * `ctx` - What the panel can read and change.
    fn controls(&mut self, ui: &mut Ui, area: Rect, ctx: &mut PanelContext) {
        const MARGIN: f32 = 10.0;
        let space = vec2(area.width() - 2.0 * MARGIN - ViewBar::AXES, 28.0);
        let place = Rect::from_min_size(area.min + vec2(MARGIN, MARGIN), space);
        let layout = Layout::left_to_right(Align::Center);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
        ui.style_mut().always_scroll_the_only_direction = true;
        let row = ScrollArea::horizontal().scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden);
        let row = row.show(&mut ui, |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            self.mode_menu(ui, ctx);
            self.camera_menu(ui);
            if ctx.game == GameState::Stopped {
                self.display_menu(ui, ctx);
                plugin_buttons(ui, ctx);
            }
        });
        let is_cut = row.content_size.x > row.inner_rect.width();
        self.row = is_cut.then_some(row.inner_rect);
    }

    /// The list of the cameras: the free one, its sides and the one of the game.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    fn camera_menu(&mut self, ui: &mut Ui) {
        let current = self.camera();
        let button = view_list(ui, tr("Camera"), current.label());
        menu(&button, |ui| {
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

    /// The list of the ways to draw. It is absent when there is only one.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `ctx` - What the panel can read and change.
    fn mode_menu(&mut self, ui: &mut Ui, ctx: &PanelContext) {
        let modes = modes(ctx);
        if modes.len() > 1 {
            let button = view_list(ui, tr("Render"), tr(self.shown_mode(&modes)));
            let button = button.on_hover_text(RENDER.symbol_or_name());
            menu(&button, |ui| self.mode_lines(ui, &modes));
        }
    }

    /// The same list under the mouse, for its key.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `opens` - Whether to open it now.
    /// * `ctx` - What the panel can read and change.
    fn mode_menu_at_pointer(&mut self, ui: &Ui, opens: bool, ctx: &PanelContext) {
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
                self.mode = (mode.label != PROJECT_MODE).then(|| mode.label.to_owned());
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
        let button = view_list(ui, tr("Display"), "");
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

    /// Lets the tool work, then shows what is selected and what is under the mouse. Also
    /// lets the user select, turn the view with the axes, and drop files.
    ///
    /// A click looks again for what is under the mouse, since the scene may have changed
    /// while it stayed there.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `response` - The view, with what the mouse does in it.
    /// * `eye` - What the image is seen from.
    /// * `tool` - The current tool. `None` to select.
    /// * `ctx` - What the panel can read and change.
    fn show_marks(
        &mut self,
        ui: &mut Ui,
        response: &Response,
        eye: &Viewpoint,
        tool: Option<&Item>,
        ctx: &mut PanelContext,
    ) {
        let area = response.rect;
        let projection = Projection::new(eye, area);
        let layers = self.layers(ctx.world);
        let is_taken = use_tool(ui, response, &projection, tool, &layers, ctx);
        let is_free = !is_taken && ui.input(|input| !input.pointer.any_down());
        let is_clicked = response.clicked() && !is_taken;
        let pointer = response.hover_pos().filter(|_| is_free || is_clicked);
        if is_clicked {
            self.under = None;
        }
        let marks = self.shows_marks.then(|| Marks::read(ctx, &projection));
        let under = pointer.and_then(|pointer| {
            let mark = marks.as_ref().and_then(|marks| marks.at(pointer));
            mark.or_else(|| self.under(eye, &projection, pointer, ctx))
        });
        if let Some(entity) = under {
            ctx.selection.hover(entity);
        }
        if is_clicked {
            select_clicked(ui, ctx, under);
        }
        if let Some(marks) = marks {
            marks.show(ui, ctx);
            for entity in ctx.selection.entities().to_vec() {
                overlay::outlines(ui, ctx, &projection, entity);
            }
            self.show_axes(ui, area, eye, &projection);
        }
        self.drop_file(ui, response, &projection, &layers, ctx);
        let is_new =
            |entity: &Entity| ctx.world.is_alive(*entity) && !ctx.selection.contains(*entity);
        if let Some(entity) = ctx.selection.hovered().filter(is_new) {
            overlay::name_tag(ui, area, ctx, &projection, entity);
        }
    }

    /// Shows the axes in a corner. The user turns the view with them, which leaves the camera of
    /// the scene.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `area` - Where the view is.
    /// * `eye` - What the image is seen from.
    /// * `projection` - How the view shows the world.
    fn show_axes(&mut self, ui: &mut Ui, area: Rect, eye: &Viewpoint, projection: &Projection) {
        let Some(turn) = overlay::orientation(ui, area, projection) else {
            return;
        };
        if self.uses_scene_camera {
            self.orbit.start_from(eye);
            self.uses_scene_camera = false;
        }
        match turn {
            Turn::By(moved) => self.orbit.turn(in_view(moved, area)),
            Turn::To(side) => self.orbit.look_from(side),
        }
    }

    /// Adds the file that is dropped on the view, where the mouse is.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `response` - The view, with what the mouse does in it.
    /// * `projection` - How the view shows the world.
    /// * `layers` - The names of the layers that the view shows. Empty for all of them.
    /// * `ctx` - What the panel can read and change.
    fn drop_file(
        &self,
        ui: &Ui,
        response: &Response,
        projection: &Projection,
        layers: &[String],
        ctx: &mut PanelContext,
    ) {
        let (world, extensions) = (ctx.world, ctx.extensions);
        let steps = ctx.session.get_or_default::<ToolSettings>().steps();
        let step = steps.map(|steps| steps.distance);
        let distance = |ray| hit(world, extensions, layers, ray).map(|(_, distance)| distance);
        let ahead = self.orbit.distance;
        drop_in_view(ui, response, projection, ctx, step, ahead, distance);
    }
}

impl SceneView {
    /// The names of the layers that the view shows, or nothing for all of them. Only the camera
    /// of the scene leaves some out.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    fn layers(&self, world: WorldView) -> Vec<String> {
        let camera = self.uses_scene_camera.then(|| {
            let (camera, _) = SceneCamera::active(&world.query())?;
            Some(camera.layers)
        });
        camera.flatten().unwrap_or_default()
    }

    /// What is under the mouse. It is only looked for when the mouse or the eye moved.
    ///
    /// # Arguments
    ///
    /// * `eye` - What the image is seen from.
    /// * `projection` - How the view shows the world.
    /// * `pointer` - Where the mouse is.
    /// * `ctx` - What the panel can read and change.
    fn under(
        &mut self,
        eye: &Viewpoint,
        projection: &Projection,
        pointer: Pos2,
        ctx: &PanelContext,
    ) -> Option<Entity> {
        let known = self.under.as_ref();
        if let Some(known) = known.filter(|it| it.pointer == pointer && it.eye == *eye) {
            return known.entity.filter(|entity| ctx.world.is_alive(*entity));
        }
        let layers = self.layers(ctx.world);
        let ray = projection.ray(pointer);
        let entity = pick(ctx.world, ctx.extensions, &layers, ray);
        self.under = Some(Under {
            pointer,
            eye: *eye,
            entity,
        });
        entity
    }
}

/// Lets the tool work. Returns whether what the mouse does is for it.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `response` - The view, with what the mouse does in it.
/// * `projection` - How the view shows the world.
/// * `tool` - The current tool. `None` to select.
/// * `layers` - The names of the layers that the view shows. Empty for all of them.
/// * `ctx` - What the panel can read and change.
fn use_tool(
    ui: &mut Ui,
    response: &Response,
    projection: &Projection,
    tool: Option<&Item>,
    layers: &[String],
    ctx: &mut PanelContext,
) -> bool {
    let (world, extensions) = (ctx.world, ctx.extensions);
    let mut tool_context = ToolContext {
        world,
        commands: ctx.commands,
        selection: ctx.selection,
        session: ctx.session,
        extensions,
        projection,
        view: response,
        pick: &|place| pick(world, extensions, layers, projection.ray(place)),
        surface: &|place| {
            let ray = projection.ray(place);
            let (_, distance) = hit(world, extensions, layers, ray)?;
            Some(ray.origin + ray.direction * distance)
        },
    };
    let is_taken = tool.and_then(|tool| tool.call(|it| it.ui(ui, &mut tool_context)));
    is_taken.unwrap_or(false)
}

/// The buttons that plugins put over the view.
///
/// # Arguments
///
/// * `ui` - Where to draw them.
/// * `ctx` - What they can read and change.
fn plugin_buttons(ui: &mut Ui, ctx: &mut PanelContext) {
    let buttons = ctx.extensions.get::<ViewButtons>();
    let buttons = in_order(ctx, buttons, |it| (it.workspace(), it.order()));
    if !buttons.is_empty() {
        let (area, _) = ui.allocate_exact_size(vec2(5.0, 18.0), Sense::hover());
        let ink = Theme::of(ui).secondary.gamma_multiply(0.5);
        ui.painter()
            .vline(area.center().x, area.y_range(), (1.0, ink));
    }
    for button in buttons {
        button.call(|button| button.ui(ui, ctx));
    }
}

/// What plugins bring for the current workspace, from the smallest order.
///
/// # Arguments
///
/// * `ctx` - Where the workspace is.
/// * `items` - What they bring for all the workspaces.
/// * `place` - The only workspace that has an item, and its order.
fn in_order<'a, T: ?Sized>(
    ctx: &PanelContext,
    items: impl Iterator<Item = Extension<'a, T>>,
    place: impl Fn(&T) -> (Option<&str>, i32),
) -> Vec<Extension<'a, T>> {
    let items = items.filter_map(|item| {
        let order = item.call(|it| {
            let (workspace, order) = place(it);
            let is_there = workspace.is_none_or(|only| ctx.workspace.uses(Some(only)));
            is_there.then_some(order)
        });
        Some((order??, item))
    });
    let mut items: Vec<_> = items.collect();
    items.sort_by_key(|(order, _)| *order);
    items.into_iter().map(|(_, item)| item).collect()
}

/// The boxes that plugins put in the bottom corners of the view, over the line that tells what a tool does. If
/// there is no room for both corners, only the right one has its boxes.
/// The mouse does nothing to the view there.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `area` - Where the view is in the window.
/// * `ctx` - What they can read and change.
fn plugin_boxes(ui: &Ui, area: Rect, ctx: &mut PanelContext) {
    let extensions = ctx.extensions;
    let is_there = |only| ctx.workspace.uses(Some(only));
    let boxes = extensions.get::<ViewBoxes>().filter_map(|it| {
        let side = it.call(|it| {
            let is_shown = it.workspace().is_none_or(is_there) && it.is_shown(ctx);
            is_shown.then(|| it.side())
        })??;
        Some((side, it))
    });
    let boxes: Vec<_> = boxes.collect();
    let area = area.with_min_y(area.top() + ViewBar::HEIGHT + ViewBar::AXES);
    let is_used = |side| boxes.iter().any(|(of, _)| *of == side);
    let both = width_of(BoxSide::Left) + width_of(BoxSide::Right) + 3.0 * BOX_MARGIN;
    let is_narrow = area.width() < both && is_used(BoxSide::Right);
    let sides = [BoxSide::Left, BoxSide::Right].into_iter();
    for side in sides.filter(|side| !is_narrow || *side == BoxSide::Right) {
        let boxes = boxes.iter().filter(|(of, _)| *of == side);
        let boxes: Vec<_> = boxes.map(|(_, it)| it).collect();
        if !boxes.is_empty() {
            side_boxes(ui, area, ctx, side, &boxes);
        }
    }
}

/// How far the boxes are from the sides of the view.
const BOX_MARGIN: f32 = 10.0;

/// How wide the boxes of a corner are.
///
/// # Arguments
///
/// * `side` - The corner.
fn width_of(side: BoxSide) -> f32 {
    match side {
        BoxSide::Left => 300.0,
        BoxSide::Right => 300.0,
    }
}

/// The boxes of a corner, if there is room for them.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `area` - Where they can be.
/// * `ctx` - What they can read and change.
/// * `side` - The corner.
/// * `boxes` - The boxes, from top to bottom.
fn side_boxes(
    ui: &Ui,
    area: Rect,
    ctx: &mut PanelContext,
    side: BoxSide,
    boxes: &[&Extension<dyn ViewBox>],
) {
    const INSIDE: f32 = 6.0;
    const SMALLEST: f32 = 40.0;
    let (pivot, corner, below) = match side {
        BoxSide::Left => (Align2::LEFT_BOTTOM, area.left_bottom(), ViewBar::LINES),
        BoxSide::Right => (Align2::RIGHT_BOTTOM, area.right_bottom(), ViewBar::HINT),
    };
    let space = vec2(
        width_of(side).min(area.width() - 2.0 * BOX_MARGIN),
        area.height() - below,
    );
    if space.min_elem() <= SMALLEST {
        return;
    }
    let inwards = BOX_MARGIN * -pivot.to_sign().x;
    let place = Area::new(ui.scope_id().with(("boxes", side)))
        .order(Order::Middle)
        .sense(Sense::click_and_drag())
        .pivot(pivot)
        .fixed_pos(corner + vec2(inwards, -below));
    let frame = Frame::new()
        .fill(Theme::of(ui).panel)
        .corner_radius(10)
        .inner_margin(INSIDE);
    place.show(ui.ctx(), |ui| {
        ui.set_max_height(space.y);
        let scroll = ScrollArea::vertical().max_height(space.y);
        scroll.min_scrolled_height(0.0).show(ui, |ui| {
            for it in boxes {
                frame.show(ui, |ui| {
                    ui.set_width(space.x - 2.0 * INSIDE);
                    it.call(|it| it.ui(ui, ctx));
                });
            }
        });
    });
}

/// Selects what the user clicks. The command key or the shift key keeps the rest selected.
///
/// # Arguments
///
/// * `ui` - Any part of the view.
/// * `ctx` - What the panel can read and change.
/// * `under` - What is under the mouse.
fn select_clicked(ui: &Ui, ctx: &mut PanelContext, under: Option<Entity>) {
    let adds = ui.input(|input| input.modifiers.command || input.modifiers.shift);
    match under {
        Some(entity) if adds => ctx.selection.toggle(entity),
        Some(entity) => ctx.selection.select(entity),
        None if adds => {}
        None => ctx.selection.clear(),
    }
}

/// Whether the user presses a key that is not for the tool.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the panel can read.
/// * `tool` - The current tool. `None` to select.
/// * `key` - The key.
fn is_pressed(ui: &Ui, ctx: &PanelContext, tool: Option<&Item>, key: Key) -> bool {
    let view = ToolView {
        world: ctx.world,
        selection: ctx.selection,
        session: ctx.session,
        extensions: ctx.extensions,
    };
    is_shortcut_pressed(ui, key) && !tool.is_some_and(|tool| tools::reads(tool, &view, key))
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

/// Gives the mouse and the keys to the game, while it runs.
///
/// # Arguments
///
/// * `response` - The image of the game.
/// * `ctx` - What the panel can read and change.
fn play(response: &Response, ctx: &mut PanelContext) {
    if ctx.game == GameState::Running {
        ctx.view.play(response);
    }
}

/// Shows the image of the scene, with round corners, and an outline during the game.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `area` - Where to draw it.
/// * `request` - What to draw.
/// * `ctx` - What the panel can read and change.
fn draw(ui: &Ui, area: Rect, request: ViewRequest, ctx: &mut PanelContext) {
    let texture = ctx.view.draw(request);
    if let Some(texture) = texture {
        Image::new((texture, area.size()))
            .corner_radius(size::PANEL_RADIUS)
            .paint_at(ui, area);
    }
    if ctx.game != GameState::Stopped {
        let line = Stroke::new(2.0, Theme::of(ui).green_text);
        let painter = ui.painter();
        painter.rect_stroke(area, size::PANEL_RADIUS, line, StrokeKind::Inside);
    }
}

/// Tells why the view cannot be drawn, and does what the user asks for then.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `area` - Where the view is in the window.
/// * `ctx` - What the panel can read and change.
fn show_errors(ui: &mut Ui, area: Rect, ctx: &mut PanelContext) {
    if ctx.view.errors().is_empty() {
        return;
    }
    match overlay::error_card(ui, area, ctx.view.errors()) {
        Some(Repair::Restart) => ctx.view.restart(),
        Some(Repair::CopyReport) => ui.ctx().copy_text(ctx.view.errors().join("\n")),
        None => {}
    }
}

/// A distance on the screen, as a fraction of the height of the view.
///
/// # Arguments
///
/// * `moved` - The distance.
/// * `area` - Where the view is.
fn in_view(moved: editor_api::egui::Vec2, area: Rect) -> Vec2 {
    Vec2::new(moved.x, moved.y) / area.height().max(1.0)
}

/// The size of an area of the screen, in pixels.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `area` - The area.
fn pixels(ui: &Ui, area: Rect) -> [u32; 2] {
    let pixels = area.size() * ui.pixels_per_point();
    [pixels.x.round() as u32, pixels.y.round() as u32]
}
