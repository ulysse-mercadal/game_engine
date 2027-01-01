//! What the mouse and the keys do in the view of the workspace.

use crate::analysis::{self, Analysis};
use crate::area::{self, Mode};
use crate::cursor_tool::{self, is_for_cursor};
use crate::display::Display;
use crate::drag::Followed;
use crate::edit_mode::{self, click, edit, first_possible, start};
use crate::handle::start_asked;
use crate::held_tool::{NEXT_WAY_TO_SELECT, Tool, use_tools};
use crate::hint::{show_motion, show_target};
use crate::in_edit;
use crate::keys::{self, is_pressed};
use crate::magnet::stops;
use crate::mesh_actions::SetMode;
use crate::next_motion::{self, start_next};
use crate::object_area;
use crate::object_drag::Kind;
use crate::object_entries::ObjectAction;
use crate::object_mode::{self, change_objects, run_on_objects};
use crate::objects;
use crate::operation_handles::show_edge;
use crate::pick::Picker;
use crate::readout;
use crate::search::SEARCH;
use crate::state::Modeling;
use crate::view_keys;
use crate::wrap::show_locked;
use editor_api::egui::{
    Area, Id, Key, KeyboardShortcut, Modifiers, Order, PointerButton, Sense, Ui,
};
use editor_api::ui_kit::Icon;
use editor_api::{Commands, WorldView};
use engine_api::ecs::Entity;
use engine_api::{Command, ResourceMap};
use modeling_editor_types::menus::ADD;
use modeling_editor_types::{MODELING, StartMotion, ToolStep, WorkOn};
use modeling_types::EditedMesh;
use scene_editor_types::{ToolContext, ToolKey, ToolSettings, ToolView, ViewTool};
use scene_render_types::Highlight;

/// Turns the edition of the mesh on and off.
pub const TOGGLE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::Tab);
pub struct ModelingTool;

impl ViewTool for ModelingTool {
    fn id(&self) -> &'static str {
        "modeling.tool"
    }

    fn label(&self) -> &'static str {
        "Modeling"
    }

    fn icon(&self) -> Icon {
        Icon::Mesh
    }

    fn key(&self) -> Option<Key> {
        None
    }

    fn order(&self) -> i32 {
        0
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    /// What a mesh and an object are changed with is not the same, so a key can do one thing for
    /// each.
    fn keys(&self, ctx: &ToolView) -> Vec<ToolKey> {
        let fallback = Modeling::default();
        let state = ctx.session.get::<Modeling>().unwrap_or(&fallback);
        let is_editing = state.edited(ctx.world, ctx.selection.main()).is_some();
        let (work_on, mut keys) = match is_editing {
            true => (WorkOn::Mesh, edit_mode::keys_of(ctx, state.selects)),
            false => (WorkOn::Objects, object_mode::keys_of(ctx)),
        };
        let mut add = |shortcuts: &[KeyboardShortcut], label| {
            let shortcuts = shortcuts.iter();
            keys.extend(shortcuts.map(|it| ToolKey {
                shortcut: *it,
                label,
            }));
        };
        if is_editing {
            add(&[TOGGLE], "Edit the mesh");
        }
        add(ADD.shortcuts, ADD.label);
        add(&[SEARCH], "Search");
        let next = KeyboardShortcut::new(Modifiers::NONE, NEXT_WAY_TO_SELECT);
        add(&[next], "Next way to select");
        for tool in Tool::all(ctx.world, ctx.extensions, work_on) {
            add(&tool.look.shortcuts, tool.look.label);
        }
        keys.extend(view_keys::keys_of(is_editing));
        keys
    }

    fn uses_drag(
        &self,
        button: PointerButton,
        modifiers: Modifiers,
        session: &ResourceMap,
    ) -> bool {
        let Some(state) = session.get::<Modeling>() else {
            return false;
        };
        let is_lasso = button == PointerButton::Secondary && Mode::of_lasso(modifiers).is_some();
        state.is_editing && is_lasso || is_for_cursor(button, modifiers, state)
    }

    fn is_busy(&self, session: &ResourceMap) -> bool {
        session.get::<Modeling>().is_some_and(Modeling::is_busy)
    }

    fn view_settings(&self, ctx: &ToolView, settings: &mut ResourceMap) {
        let Some(state) = ctx.session.get::<Modeling>() else {
            return;
        };
        if let Some(edited) = state.edited(ctx.world, ctx.selection.main()) {
            let details = ctx.session.get::<Display>().map(|it| it.details);
            let analysis = ctx.session.get::<Analysis>();
            settings.get_or_default::<Highlight>().without = Some(edited.object);
            settings.insert(EditedMesh {
                object: edited.object,
                selects: state.selects,
                sees_through: state.sees_through,
                scale: state.scale,
                details: details.unwrap_or_default(),
                findings: analysis.and_then(Analysis::findings),
            });
        }
    }

    /// The state is taken out of the session, for the context to be used with it, and
    /// put back at the end.
    fn ui(&self, ui: &mut Ui, ctx: &mut ToolContext) -> bool {
        let mut state = ctx.session.remove::<Modeling>().unwrap_or_default();
        state.scale = ui.pixels_per_point();
        readout::show(ui, ctx, &state);
        let is_taken = update(ui, ctx, &mut state);
        show_locked(ui, state.has_motion() || state.next_motion.is_some());
        if state.is_busy() {
            ctx.commands.hold_shortcuts();
            shield(ui);
        }
        let edited = state.edited(ctx.world, ctx.selection.main());
        analysis::follow(ui, ctx, edited.as_ref());
        let path = edited.map(|edited| edited.path);
        if let Some(change) = in_edit::change(ctx.world, path) {
            ctx.commands.preview(change);
        }
        if let Some(drag) = &state.drag {
            drag.show(ctx);
        }
        ctx.session.insert(state);
        is_taken
    }

    fn leave(&self, world: WorldView) -> Vec<Box<dyn Command>> {
        in_edit::take_back(world)
    }
}

/// Covers the whole window, for the click that ends a gesture not to press a button.
///
/// # Arguments
///
/// * `ui` - The view.
fn shield(ui: &Ui) {
    let window = ui.ctx().content_rect();
    let area = Area::new(Id::unique("modeling shield")).order(Order::Foreground);
    area.fixed_pos(window.min).show(ui.ctx(), |ui| {
        ui.allocate_rect(window, Sense::click_and_drag());
    });
}

/// Does what the user asks for in this frame. Returns whether the mouse is for the
/// tool.
///
/// The click that ended an operation does nothing else.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
fn update(ui: &mut Ui, ctx: &mut ToolContext, state: &mut Modeling) -> bool {
    cursor_tool::draw(ui, ctx);
    let asked = state.asked.take();
    let ends_nothing = !std::mem::take(&mut state.ignores_mouse);
    if go_on(ui, ctx, state) || start_next(ui, ctx, state) {
        return true;
    }
    if !ends_nothing {
        state.ignores_mouse = ui.input(|input| input.pointer.any_down());
        return true;
    }
    if std::mem::take(&mut state.moves_copies) {
        let action = ObjectAction::Follow(Kind::Move);
        run_on_objects(ui, ctx, state, action);
    }
    if !state.is_tool_busy {
        cursor_tool::follow_mouse(ui, ctx, state);
    }
    let is_over = ctx.view.contains_pointer() && keys::are_free(ui);
    let main = ctx.selection.main();
    let edited = state.edited(ctx.world, main);
    if std::mem::take(&mut state.grabs) {
        ctx.session.insert(StartMotion {
            operation: "mesh.move",
            center: None,
            limit: None,
            is_straight: false,
        });
        start_asked(ui, ctx, state, edited.as_ref());
        return true;
    }
    view_keys::read(ui, ctx, state, edited.as_ref(), is_over);
    let step = use_tools(ui, ctx, state, edited.as_ref(), is_over);
    if step != ToolStep::Waits {
        start_asked(ui, ctx, state, edited.as_ref());
        state.ignores_mouse = !state.is_busy();
        ui.request_repaint();
        return true;
    }
    let leaves = edited.is_some() && is_over && is_pressed(ui, &[TOGGLE]);
    if let Some(main) = main.filter(|_| leaves) {
        toggle_editing(state, ctx.world, ctx.commands, main);
    }
    if ctx.view.contains_pointer() && is_pressed(ui, &[TOGGLE]) {
        keys::leave_controls(ui);
    }
    match state.edited(ctx.world, main) {
        Some(edited) => {
            edit(ui, ctx, state, &edited, is_over, asked);
            true
        }
        None => {
            change_objects(ui, ctx, state, is_over, asked);
            state.cursor_button.is_some() || state.has_tool
        }
    }
}

/// Goes from the objects to the mesh of one, or back.
///
/// # Arguments
///
/// * `state` - What the user is doing.
/// * `world` - Where the object is.
/// * `commands` - What makes the change.
/// * `main` - The object.
pub fn toggle_editing(state: &Modeling, world: WorldView, commands: &mut Commands, main: Entity) {
    let is_editing = state.edited(world, Some(main)).is_some();
    if is_editing || objects::can_edit(world, main) {
        commands.act(&SetMode {
            object: Some(main),
            is_editing: Some(!is_editing),
            ..SetMode::default()
        });
    }
}

/// Follows what already started. Returns whether there was something.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
fn go_on(ui: &mut Ui, ctx: &mut ToolContext, state: &mut Modeling) -> bool {
    if !state.is_moving() {
        return false;
    }
    next_motion::read_keys(ui, ctx, state);
    let is_local = ctx.session.get_or_default::<ToolSettings>().axes.is_local();
    let stops = stops(ui, ctx.session);
    if let Some(drag) = state.object_drag.take() {
        show_target(ui, ctx, drag.target());
        show_motion(ui, ctx, drag.motion(), drag.axes(), Ok(drag.value()));
        state.object_drag = drag.follow(ui, ctx, stops, is_local);
    }
    let again = state.drag.as_ref();
    let again = again.filter(|drag| is_pressed(ui, drag.again()));
    let again = again.and_then(|drag| first_possible(ctx, drag.next()));
    if let Some((drag, choice)) = again.and_then(|choice| Some((state.drag.take()?, choice))) {
        let edited = drag.give_up();
        start(ui, ctx, state, &edited, choice);
    } else if let Some(drag) = state.drag.take() {
        show_target(ui, ctx, drag.target());
        show_motion(ui, ctx, drag.motion(), drag.axes(), drag.value());
        show_edge(ui, ctx, &drag);
        let (cage, sees_through) = (&mut state.cage, state.sees_through);
        match drag.follow(ui, ctx, cage, sees_through, stops, is_local) {
            Followed::GoesOn(drag) => state.drag = Some(drag),
            Followed::Ended => {}
            Followed::Clicked(edited, pressed) => {
                let modifiers = ui.input(|input| input.modifiers);
                click(ctx, state, &edited, pressed, modifiers);
            }
        }
    }
    if let Some(area) = state.area.take() {
        let view = ctx.view.rect;
        state.area = match state.edited(ctx.world, ctx.selection.main()) {
            Some(edited) => {
                let (projection, domain) = (ctx.projection, state.selects);
                let picker = Picker::new(&mut state.cage, &edited, projection, state.sees_through);
                area.follow(ui, view, &mut |zone, mode, stroke| {
                    let found = (zone, mode, stroke);
                    area::select_elements(&picker, &edited, domain, ctx.commands, found);
                })
            }
            None => area.follow(ui, view, &mut |zone, mode, _| {
                object_area::select(ctx, zone, mode);
            }),
        };
    }
    if let Some(area::Area::Brush { radius, .. }) = &state.area {
        state.circle = *radius;
    }
    state.ignores_mouse = !state.is_moving();
    ui.request_repaint();
    true
}
