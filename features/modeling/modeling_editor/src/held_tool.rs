//! The tools of the view, and the one that the user holds.

use crate::add_mesh::shapes_to_draw;
use crate::aimed::Aimed;
use crate::edit_mode::{BOX, CIRCLE};
use crate::keys;
use crate::menus::Line;
use crate::operation_handles::{KnownAnchor, use_operation};
use crate::operations::{Choice, choices};
use crate::own_tool::OwnTool;
use crate::pick::Picker;
use crate::state::{Edited, Modeling, Running};
use edit_mesh_types::Domain;
use editor_api::WorldView;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Ui};
use engine_api::{Extensions, ResourceMap};
use modeling_editor_types::menus::ADD;
use modeling_editor_types::{
    HeldTool, MeshInView, MeshToolContext, MeshToolLook, MeshTools, ShapeToDraw, ToolChoices,
    ToolStep, WorkOn, operation_look,
};
use scene_editor_types::ToolContext;

/// Goes from one tool that selects to the next one.
pub const NEXT_WAY_TO_SELECT: Key = Key::W;

/// A tool that the user can hold.
#[derive(Clone)]
pub struct Tool {
    pub look: MeshToolLook,
    kind: Kind,
    /// The other operations that it can do.
    ways: Vec<Choice>,
}

/// What a tool does.
#[derive(Clone)]
enum Kind {
    Own(OwnTool),
    /// A [`MeshTool`](modeling_editor_types::MeshTool) of a plugin.
    Plugin,
    Operation(Box<Choice>),
}

impl Tool {
    /// The tools for what the user changes, in order.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, which has the operations.
    /// * `extensions` - What the plugins bring to the editor.
    /// * `work_on` - What the user changes.
    pub fn all(world: WorldView, extensions: &Extensions, work_on: WorkOn) -> Vec<Self> {
        let own = OwnTool::ALL.into_iter().map(|own| Self {
            look: own.look(work_on),
            kind: Kind::Own(own),
            ways: Vec::new(),
        });
        let plugins = extensions.get::<MeshTools>();
        let plugins = plugins.filter_map(|tool| tool.call(|tool| tool.look()));
        let plugins = plugins.map(|look| Self {
            look,
            kind: Kind::Plugin,
            ways: Vec::new(),
        });
        let choices = choices(world, extensions);
        let operations = choices.iter().filter_map(|choice| {
            let look = choice.entry.tool.clone()?;
            let ways = choices
                .iter()
                .filter(|way| way.entry.way_of == Some(look.id));
            Some(Self {
                ways: ways.map(|way| way.as_tool(&look)).collect(),
                kind: Kind::Operation(Box::new(choice.clone())),
                look,
            })
        });
        let all = own.chain(plugins).chain(operations);
        let is_for = |tool: &Self| tool.look.work_on.is_none_or(|only| only == work_on);
        let mut all: Vec<_> = all.filter(is_for).collect();
        all.sort_by_key(|tool| (tool.look.section.order, tool.look.order));
        all
    }

    /// The keys that do the same as the tool.
    pub fn shortcuts(&self) -> &[KeyboardShortcut] {
        match &self.kind {
            Kind::Operation(choice) => &choice.entry.shortcuts,
            _ => &self.look.shortcuts,
        }
    }

    /// The keys to write beside it in a menu. Those of the tools that select also work while another tool is held, so they
    /// are not in [`shortcuts`](Self::shortcuts).
    pub fn shown_shortcuts(&self) -> &[KeyboardShortcut] {
        const BOXES: &[KeyboardShortcut] = &[KeyboardShortcut::new(Modifiers::NONE, BOX)];
        const CIRCLES: &[KeyboardShortcut] = &[KeyboardShortcut::new(Modifiers::NONE, CIRCLE)];
        match self.own() {
            Some(OwnTool::Select) => BOXES,
            Some(OwnTool::Circle) => CIRCLES,
            _ => self.shortcuts(),
        }
    }

    /// Whether a line of a menu does the same as the tool.
    ///
    /// # Arguments
    ///
    /// * `line` - The line.
    pub fn does(&self, line: &Line) -> bool {
        let has_its_name = line.label() == self.look.label;
        match line {
            Line::Operation(choice) => {
                let is_it = |way: &Choice| {
                    way.look.id() == choice.look.id() && way.entry.label == choice.entry.label
                };
                let is_usual = matches!(&self.kind, Kind::Operation(usual) if is_it(usual));
                is_usual || has_its_name || self.ways.iter().any(is_it)
            }
            Line::Object(_) => has_its_name,
            Line::Tool(tool) => tool.look.id == self.look.id,
            Line::Action(_) => false,
        }
    }

    /// Whether the user holds it.
    ///
    /// # Arguments
    ///
    /// * `held` - What they hold.
    pub fn is_held(&self, held: HeldTool) -> bool {
        match held.id {
            Some(id) => self.look.id == id,
            None => matches!(self.kind, Kind::Own(OwnTool::Select)),
        }
    }

    /// What the user holds once they choose it. The one that they hold already is let go.
    ///
    /// # Arguments
    ///
    /// * `held` - What they hold.
    pub fn chosen(&self, held: HeldTool) -> HeldTool {
        let is_let_go = self.is_held(held) || self.is_held(HeldTool::default());
        HeldTool {
            id: (!is_let_go).then_some(self.look.id),
            is_for_once: false,
        }
    }

    /// The one of the workspace that it is. `None` for an operation or a tool of a plugin.
    pub fn own(&self) -> Option<OwnTool> {
        match self.kind {
            Kind::Own(own) => Some(own),
            _ => None,
        }
    }

    /// The operation that it does unless the user chose another way. `None` if it does none.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins bring to the editor.
    pub fn usual(&self, extensions: &Extensions) -> Option<Choice> {
        match &self.kind {
            Kind::Operation(usual) => Some((**usual).clone()),
            _ => Choice::of_tool(extensions, &self.look),
        }
    }

    /// The way to use the tool that does an operation: `Some(None)` for the usual one. `None` if the tool does not do
    /// it.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins bring to the editor.
    /// * `running` - The operation.
    pub fn way_of(
        &self,
        extensions: &Extensions,
        running: Running,
    ) -> Option<Option<&'static str>> {
        let is_it = |choice: &Choice| {
            let is_same = running.label.is_none_or(|it| choice.entry.label == it);
            choice.look.id() == running.operation && is_same
        };
        if let Some(way) = self.ways.iter().find(|way| is_it(way)) {
            return Some(Some(way.entry.label));
        }
        let usual = self.usual(extensions)?;
        let does = match self.kind {
            Kind::Operation(_) => is_it(&usual),
            _ => usual.look.id() == running.operation,
        };
        does.then_some(None)
    }

    /// The operations that it can do while the user selects these elements, the usual one first. Empty if there
    /// is no choice.
    ///
    /// # Arguments
    ///
    /// * `selects` - The kind of the elements.
    pub fn ways(&self, selects: Domain) -> Vec<&Choice> {
        let Kind::Operation(usual) = &self.kind else {
            return Vec::new();
        };
        let ways = [&**usual].into_iter().chain(&self.ways);
        let ways: Vec<_> = ways.filter(|way| way.is_for(selects)).collect();
        if ways.len() > 1 { ways } else { Vec::new() }
    }

    /// The operation that it does with what the user chose for it, and what these choices are kept for in the
    /// [`ToolChoices`]. `None` if it does none.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins bring to the editor.
    /// * `session` - What has the choices, and the shape that the user draws.
    /// * `selects` - The kind of the elements that the user selects.
    pub fn operation(
        &self,
        extensions: &Extensions,
        session: &mut ResourceMap,
        selects: Domain,
    ) -> Option<(Choice, &'static str)> {
        let shape = session.get::<ShapeToDraw>();
        let shape = shape.filter(|_| self.look.draws_shapes);
        let way = session.get::<ToolChoices>();
        let way = way.and_then(|choices| choices.way(self.look.id));
        let mut ways = self.ways.iter();
        let way = ways.find(|it| Some(it.entry.label) == way && it.is_for(selects));
        let (choice, id) = match (&self.kind, shape) {
            (Kind::Operation(usual), _) => match way {
                Some(way) => (way.clone(), way.entry.label),
                None => ((**usual).clone(), self.look.id),
            },
            (_, Some(shape)) => {
                let look = operation_look(extensions, shape.kind)?;
                let mut entries = look.entries.iter();
                let entry = entries.find(|entry| entry.menu == Some(&ADD))?.clone();
                (Choice { look, entry }, shape.kind)
            }
            _ => (Choice::of_tool(extensions, &self.look)?, self.look.id),
        };
        let choices = session.get_or_default::<ToolChoices>();
        Some((choice.with(choices.of(id)), id))
    }
}

/// Changes the tool that the user holds.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
/// * `session` - What has the tool.
/// * `new` - The new one.
pub fn hold(extensions: &Extensions, session: &mut ResourceMap, new: HeldTool) {
    let old = *session.get_or_default::<HeldTool>();
    if new.id != old.id {
        leave(extensions, session, old);
    }
    session.insert(new);
}

/// Gives a tool to the user, or takes it back if they hold it. One that draws shapes starts with the first of them.
///
/// # Arguments
///
/// * `world` - The scene, which has the operations.
/// * `extensions` - What the plugins bring to the editor.
/// * `session` - What has the tool.
/// * `tool` - The tool.
/// * `held` - What the user holds.
pub fn take(
    world: WorldView,
    extensions: &Extensions,
    session: &mut ResourceMap,
    tool: &Tool,
    held: HeldTool,
) {
    if tool.look.draws_shapes && session.get::<ShapeToDraw>().is_none() {
        let shapes = shapes_to_draw(world, extensions);
        if let Some(first) = shapes.into_iter().next() {
            session.insert(first);
        }
    }
    hold(extensions, session, tool.chosen(held));
}

/// Does what the tool that the user holds does.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change, if they do.
/// * `is_over` - Whether the mouse is over the view, and the keys are for it.
pub fn use_tools(
    ui: &mut Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    edited: Option<&Edited>,
    is_over: bool,
) -> ToolStep {
    let work_on = match edited {
        Some(_) => WorkOn::Mesh,
        None => WorkOn::Objects,
    };
    let tools = Tool::all(ctx.world, ctx.extensions, work_on);
    let mut held = *ctx.session.get_or_default::<HeldTool>();
    if !state.is_tool_busy {
        held = by_key(ui, ctx, &tools, held, is_over);
    }
    let tool = tools.iter().find(|tool| tool.is_held(held));
    if tool.is_none() {
        held = HeldTool::default();
    }
    hold(ctx.extensions, ctx.session, held);
    state.own_tool = OwnTool::Select;
    let own = tool.and_then(Tool::own);
    let effect = own.and_then(|own| state.effects.get(&own));
    state.effect = effect.copied().unwrap_or_default();
    state.held_operation = None;
    match tool.map(|tool| &tool.kind) {
        Some(Kind::Own(own)) => state.own_tool = *own,
        Some(Kind::Operation(_)) => {
            let does = tool.and_then(|it| it.operation(ctx.extensions, ctx.session, state.selects));
            state.held_operation = does.map(|(choice, _)| choice);
        }
        Some(Kind::Plugin) | None => {}
    }
    if state.held_operation.is_none() || edited.is_none() {
        ctx.session.remove::<KnownAnchor>();
        ctx.session.remove::<Aimed>();
    }
    let step = held
        .id
        .and_then(|id| run(ui, ctx, state, edited, id, is_over));
    let step = step.unwrap_or_else(|| match edited {
        Some(edited) => use_operation(ui, ctx, state, edited),
        None => ToolStep::Waits,
    });
    state.is_tool_busy = step == ToolStep::Busy;
    let is_left = step == ToolStep::Done && held.is_for_once;
    let is_stopped = step == ToolStep::Waits && is_over && keys::is_key_pressed(ui, Key::Escape);
    if is_left || is_stopped {
        hold(ctx.extensions, ctx.session, HeldTool::default());
    }
    let is_held = !(is_left || is_stopped);
    state.has_tool = is_held && tool.is_some_and(|tool| !tool.look.selects);
    step
}

/// The tool that the user holds once they pressed a key.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `tools` - The tools.
/// * `held` - The one that they hold.
/// * `is_over` - Whether the keys are for the view.
fn by_key(
    ui: &Ui,
    ctx: &mut ToolContext,
    tools: &[Tool],
    held: HeldTool,
    is_over: bool,
) -> HeldTool {
    if !is_over {
        return held;
    }
    for shortcut in tools.iter().flat_map(|tool| &tool.look.shortcuts) {
        ctx.commands.hold_shortcut(*shortcut);
    }
    ctx.commands
        .hold_shortcut(KeyboardShortcut::new(Modifiers::NONE, NEXT_WAY_TO_SELECT));
    if keys::is_key_pressed(ui, NEXT_WAY_TO_SELECT) {
        return next_way_to_select(tools, held);
    }
    let mut looks = tools.iter().map(|tool| &tool.look);
    match looks.find(|look| keys::is_pressed(ui, &look.shortcuts)) {
        Some(look) => HeldTool {
            id: Some(look.id),
            is_for_once: true,
        },
        None => held,
    }
}

/// The next tool that selects, or the first one if the user holds something else.
///
/// # Arguments
///
/// * `tools` - The tools, in order.
/// * `held` - What the user holds.
fn next_way_to_select(tools: &[Tool], held: HeldTool) -> HeldTool {
    let ways = tools.iter();
    let ways = ways.filter(|tool| tool.own().is_some_and(|own| own != OwnTool::Cursor));
    let ways: Vec<_> = ways.collect();
    let current = ways.iter().position(|tool| tool.is_held(held));
    let next = current.map_or(0, |current| (current + 1) % ways.len());
    ways.get(next)
        .map_or(held, |next| next.chosen(HeldTool::default()))
}

/// Lets the tool that the user holds follow the mouse. `None` if its plugin is gone.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change, if they do.
/// * `id` - The tool.
/// * `has_keys` - Whether the keys are for the view.
fn run(
    ui: &mut Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    edited: Option<&Edited>,
    id: &str,
    has_keys: bool,
) -> Option<ToolStep> {
    let mut tools = ctx.extensions.get::<MeshTools>();
    let tool = tools.find(|tool| tool.call(|tool| tool.look().id == id) == Some(true))?;
    let (cage, projection) = (&mut state.cage, ctx.projection);
    let (sees_through, selects) = (state.sees_through, state.selects);
    let picker = edited.map(|edited| Picker::new(cage, edited, projection, sees_through));
    let edited = edited
        .zip(picker.as_ref())
        .map(|(edited, picker)| MeshInView {
            object: edited.object,
            mesh: edited.mesh.clone(),
            place: edited.place,
            selects,
            sight: picker,
        });
    let mut ctx = MeshToolContext {
        tool: ctx,
        edited,
        has_keys,
    };
    tool.call(|tool| tool.ui(ui, &mut ctx))
}

/// Forgets what the user started with a tool.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
/// * `session` - What the tool remembers.
/// * `held` - The tool.
fn leave(extensions: &Extensions, session: &mut ResourceMap, held: HeldTool) {
    for tool in extensions.get::<MeshTools>() {
        tool.call(|tool| {
            if Some(tool.look().id) == held.id {
                tool.leave(session);
            }
        });
    }
}
