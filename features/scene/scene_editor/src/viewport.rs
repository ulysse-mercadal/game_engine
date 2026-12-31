use crate::drop::drop_in_view;
use crate::marks::Marks;
use crate::orbit::Orbit;
use crate::overlay::{self, Repair, Turn};
use crate::picking::{Seen, all_drawn, hit, pick};
use crate::tools::{self, Item};
use crate::view_bar::{FRAME_ALL, ISOLATE};
use editor_api::egui::{
    Align2, Area, Context, Frame, Image, Key, Order, PointerButton, Pos2, Rect, Response,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, vec2,
};
use editor_api::ui_kit::{Icon, Theme, size};
use editor_api::{
    GameState, KeypadKey, Panel, PanelContext, Scroll, ViewRequest, Viewpoint, is_shortcut_pressed,
};
use engine_api::Extension;
use engine_api::ecs::Entity;
use glam::Vec2;
use scene_editor_types::{
    AskedView, BoxSide, FOCUS, Projection, RENDER, Side, ToolContext, ToolSettings, ToolView,
    ViewBar, ViewBox, ViewBoxes, ViewModes, ViewOverlays, corner_height,
};
use scene_render_types::{Highlight, OpaqueView, camera_viewpoint};
use scene_types::{Camera as SceneCamera, LeftOut};
use std::collections::HashSet;

/// The scene as it is drawn, seen from a free camera or from the one of the game.
pub struct SceneView {
    pub orbit: Orbit,
    scroll: Scroll,
    pub uses_scene_camera: bool,
    /// Label of the way to draw. `None` for the one of the project.
    pub mode: Option<String>,
    /// Lines around the selected entities, and the axes.
    pub shows_marks: bool,
    /// Labels of the overlays that the user showed or hid, unlike at first.
    pub switched: HashSet<String>,
    under: Option<Under>,
    /// Where the row of lists scrolls, when it is too long for the view.
    pub row: Option<Rect>,
    /// Whether the drag that goes on is for the tool, whatever keys are pressed since.
    is_tool_dragged: bool,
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

    /// No tool is held where the view is not drawn. Other panels may show the scene there.
    fn follow(&mut self, _: &Context, ctx: &mut PanelContext) {
        tools::leave_others(None, ctx);
    }

    /// The view does not move while the game has the focus, since the mouse is for it,
    /// nor while the tool is busy.
    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let space = ui.available_size();
        let response = ui.allocate_response(space, Sense::click_and_drag());
        let tool = tools::current(ctx.extensions, ctx.session, ctx.workspace);
        let tool = tool.as_ref();
        tools::leave_others(tool, ctx);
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
        let mut isolates = ISOLATE.into_iter();
        let isolates = isolates.any(|key| is_free && is_pressed(ui, ctx, tool, key));
        if isolates && !ui.ctx().egui_wants_keyboard_input() {
            self.isolate(ctx);
        }
        if let Some(asked) = ctx.session.remove::<AskedView>() {
            self.change(asked, ctx);
        }
        let mut request = self.request(ui, area, viewpoint, ctx);
        if let Some(tool) = tool.filter(|_| ctx.game == GameState::Stopped) {
            let view = ToolView::of(ctx);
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
            self.keypad(ui, ctx, tool);
            let mut keys = FOCUS.into_iter();
            if keys.any(|key| is_pressed(ui, ctx, tool, key)) {
                self.frame(ctx, ctx.selection.entities());
            }
            if is_pressed(ui, ctx, tool, FRAME_ALL) {
                self.go_to(ctx, &all_drawn(ctx.world, &self.seen(ctx).left_out));
            }
        }
    }

    /// Turns the eye with the numeric keypad: 1, 3 and 7 look from a side, or from the other one with the command key,
    /// 5 removes the perspective, the arrows turn around the scene, and the point shows what is selected.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - What the panel can read.
    /// * `tool` - The current tool. `None` to select.
    fn keypad(&mut self, ui: &Ui, ctx: &PanelContext, tool: Option<&Item>) {
        /// In points of the mouse.
        const STEP: f32 = 33.0;
        let is_busy = tool.and_then(|tool| tool.call(|tool| tool.is_busy(ctx.session)));
        if is_busy == Some(true) || ui.ctx().text_edit_focused() {
            return;
        }
        for (key, modifiers) in KeypadKey::pressed(ui) {
            let side = |side, other| if modifiers.command { other } else { side };
            match key {
                KeypadKey::Digit(1) => self.orbit.look_from(side(Side::Front, Side::Back)),
                KeypadKey::Digit(3) => self.orbit.look_from(side(Side::Right, Side::Left)),
                KeypadKey::Digit(7) => self.orbit.look_from(side(Side::Top, Side::Bottom)),
                KeypadKey::Digit(5) => self.orbit.is_orthographic ^= true,
                KeypadKey::Digit(4) => self.orbit.turn(Vec2::new(STEP, 0.0)),
                KeypadKey::Digit(6) => self.orbit.turn(Vec2::new(-STEP, 0.0)),
                KeypadKey::Digit(8) => self.orbit.turn(Vec2::new(0.0, STEP)),
                KeypadKey::Digit(2) => self.orbit.turn(Vec2::new(0.0, -STEP)),
                KeypadKey::Point => self.frame(ctx, ctx.selection.entities()),
                KeypadKey::Digit(_) => {}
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
        let mut modes = modes.filter_map(|mode| {
            mode.call(|it| {
                let is_current = self.mode.as_deref() == Some(it.label);
                is_current.then(|| (it.pipeline.clone(), OpaqueView(it.is_opaque)))
            })
        });
        if let Some((pipeline, opaque)) = modes.find_map(|mode| mode) {
            request.pipeline = Some(pipeline);
            request.settings.insert(opaque);
        }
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
        if let Some(left_out) = ctx.session.get::<LeftOut>() {
            request.settings.insert(left_out.clone());
        }
        request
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
        let seen = self.seen(ctx);
        let is_taken = use_tool(ui, response, &projection, tool, &seen, ctx);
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
        self.drop_file(ui, response, &projection, &seen, ctx);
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
    /// * `seen` - What the view shows.
    /// * `ctx` - What the panel can read and change.
    fn drop_file(
        &self,
        ui: &Ui,
        response: &Response,
        projection: &Projection,
        seen: &Seen,
        ctx: &mut PanelContext,
    ) {
        let (world, extensions) = (ctx.world, ctx.extensions);
        let steps = ctx.session.get_or_default::<ToolSettings>().steps();
        let step = steps.map(|steps| steps.distance);
        let distance = |ray| hit(world, extensions, seen, ray).map(|(_, distance)| distance);
        let ahead = self.orbit.distance;
        drop_in_view(ui, response, projection, ctx, step, ahead, distance);
    }
}

impl SceneView {
    /// The objects that the view shows. Only the camera of the scene leaves some layers out.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read.
    fn seen(&self, ctx: &PanelContext) -> Seen {
        let camera = self.uses_scene_camera.then(|| {
            let (camera, _) = SceneCamera::active(&ctx.world.query())?;
            Some(camera.layers)
        });
        Seen {
            layers: camera.flatten().unwrap_or_default(),
            left_out: ctx.session.get::<LeftOut>().cloned().unwrap_or_default(),
        }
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
        let seen = self.seen(ctx);
        let ray = projection.ray(pointer);
        let entity = pick(ctx.world, ctx.extensions, &seen, ray);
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
/// * `seen` - What the view shows.
/// * `ctx` - What the panel can read and change.
fn use_tool(
    ui: &mut Ui,
    response: &Response,
    projection: &Projection,
    tool: Option<&Item>,
    seen: &Seen,
    ctx: &mut PanelContext,
) -> bool {
    let (world, extensions) = (ctx.world, ctx.extensions);
    let mut tool_context = ToolContext {
        world,
        commands: ctx.commands,
        selection: ctx.selection,
        session: ctx.session,
        extensions,
        looks: ctx.looks,
        projection,
        view: response,
        pick: &|place| pick(world, extensions, seen, projection.ray(place)),
        surface: &|place| {
            let ray = projection.ray(place);
            let (_, distance) = hit(world, extensions, seen, ray)?;
            Some(ray.origin + ray.direction * distance)
        },
    };
    let is_taken = tool.and_then(|tool| tool.call(|it| it.ui(ui, &mut tool_context)));
    is_taken.unwrap_or(false)
}

/// What plugins bring for the current workspace, from the smallest order.
///
/// # Arguments
///
/// * `ctx` - Where the workspace is.
/// * `items` - What they bring for all the workspaces.
/// * `place` - The only workspace that has an item, and its order.
pub fn in_order<'a, T: ?Sized>(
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
/// * `view` - Where the view is.
/// * `ctx` - What they can read and change.
/// * `side` - The corner.
/// * `boxes` - The boxes, from top to bottom.
fn side_boxes(
    ui: &Ui,
    view: Rect,
    ctx: &mut PanelContext,
    side: BoxSide,
    boxes: &[&Extension<dyn ViewBox>],
) {
    const INSIDE: f32 = 6.0;
    const SMALLEST: f32 = 40.0;
    let area = view.with_min_y(view.top() + ViewBar::HEIGHT + ViewBar::AXES);
    let (pivot, corner, below) = match side {
        BoxSide::Left => (
            Align2::LEFT_BOTTOM,
            area.left_bottom(),
            corner_height(ui, view),
        ),
        BoxSide::Right => (Align2::RIGHT_BOTTOM, area.right_bottom(), BOX_MARGIN),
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
                if it.call(|it| it.has_panel(ctx)) == Some(false) {
                    it.call(|it| it.ui(ui, ctx));
                    continue;
                }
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
    let view = ToolView::of(ctx);
    is_shortcut_pressed(ui, key) && !tool.is_some_and(|tool| tools::reads(tool, &view, key))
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
