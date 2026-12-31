//! The tools of the view, and their buttons in the toolbar.

use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit::{Icon, tool_toggle, tr};
use editor_api::{ActionContext, PanelContext, ToolbarPart, Workspace, is_shortcut_pressed};
use engine_api::{Batch, Extension, Extensions, ResourceMap};
use scene_editor_types::{SELECT, ToolSettings, ToolView, ViewTool, ViewTools};

/// A tool of a plugin.
pub type Item<'a> = Extension<'a, dyn ViewTool>;

pub struct ToolButtons;

struct Tool {
    id: &'static str,
    label: &'static str,
    icon: Icon,
    key: Option<Key>,
}

impl ToolbarPart for ToolButtons {
    fn order(&self) -> i32 {
        0
    }

    /// Nothing when there is no other tool than the one that selects.
    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let tools = all(ctx.extensions);
        if tools.len() == 1 {
            return;
        }
        let held = current(ctx.extensions, ctx.session, ctx.workspace);
        let view = ToolView {
            world: ctx.world,
            selection: ctx.selection,
            session: ctx.session,
            extensions: ctx.extensions,
            looks: ctx.looks,
        };
        let is_kept = |key: Key| held.as_ref().is_some_and(|tool| reads(tool, &view, key));
        let pressed = tools.iter().rposition(|tool| {
            let is_pressed = |key: Key| is_shortcut_pressed(ui, key) && !is_kept(key);
            tool.key.is_some_and(is_pressed)
        });
        let settings = ctx.session.get_or_default::<ToolSettings>();
        for (index, tool) in tools.iter().enumerate() {
            let is_current = settings.tool == tool.id;
            let name = match tool.key {
                Some(key) => format!("{} ({})", tool.label, key.symbol_or_name()),
                None => tool.label.to_owned(),
            };
            let button = tool_toggle(ui, tool.icon, tool.label, is_current).on_hover_text(name);
            if button.clicked() || pressed == Some(index) {
                settings.tool = tool.id.to_owned();
            }
        }
    }
}

/// Whether a key without modifiers is for a tool.
///
/// # Arguments
///
/// * `tool` - The tool.
/// * `view` - What it can read.
/// * `key` - The key.
pub fn reads(tool: &Item, view: &ToolView, key: Key) -> bool {
    let shortcut = KeyboardShortcut::new(Modifiers::NONE, key);
    let is_read = tool.call(|tool| {
        let mut keys = tool.keys(view).into_iter();
        tool.is_busy(view.session) || keys.any(|it| it.shortcut == shortcut)
    });
    is_read.unwrap_or(false)
}

/// Selecting, then what plugins add for the workspaces that share their tools.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
fn all(extensions: &Extensions) -> Vec<Tool> {
    let tools = extensions.get::<ViewTools>();
    let is_shared = |tool: &Item| tool.call(|tool| tool.workspace().is_none()) == Some(true);
    let added = tools.filter(is_shared).filter_map(|tool| {
        tool.call(|tool| {
            let description = Tool {
                id: tool.id(),
                label: tr(tool.label()),
                icon: tool.icon(),
                key: tool.key(),
            };
            (tool.order(), description)
        })
    });
    let mut added: Vec<_> = added.collect();
    added.sort_by_key(|(order, _)| *order);
    let select = Tool {
        id: SELECT,
        label: tr("Select"),
        icon: Icon::Select,
        key: Some(Key::Q),
    };
    let added = added.into_iter().map(|(_, tool)| tool);
    std::iter::once(select).chain(added).collect()
}

/// The tool that the user holds. `None` to select.
///
/// A workspace that has a tool of its own always uses it. A tool that has no button in
/// the workspace is not used, since the user could not see which one it is.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
/// * `session` - What the editor remembers.
/// * `workspace` - The current workspace.
pub fn current<'a>(
    extensions: &'a Extensions,
    session: &mut ResourceMap,
    workspace: &Workspace,
) -> Option<Item<'a>> {
    let chosen = &session.get_or_default::<ToolSettings>().tool;
    let is_own = |tool: &dyn ViewTool| {
        let of = tool.workspace();
        of.is_some() && workspace.uses(of)
    };
    let is_chosen = |tool: &dyn ViewTool| {
        tool.id() == chosen && tool.workspace().is_none() && workspace.uses(None)
    };
    let mut tools = extensions.get::<ViewTools>();
    let own = tools.find(|tool| tool.call(is_own) == Some(true));
    let mut tools = extensions.get::<ViewTools>();
    own.or_else(|| tools.find(|tool| tool.call(is_chosen) == Some(true)))
}

/// Takes back what the tools that the user does not hold still show.
///
/// # Arguments
///
/// * `current` - The one that the user holds. `None` to select.
/// * `ctx` - What the view can read and change.
pub fn leave_others(current: Option<&Item>, ctx: &mut PanelContext) {
    let current = current.and_then(|tool| tool.call(|tool| tool.id()));
    let tools = ctx.extensions.get::<ViewTools>();
    let left = tools.filter_map(|tool| {
        tool.call(|tool| match Some(tool.id()) == current {
            true => Vec::new(),
            false => tool.leave(ctx.world),
        })
    });
    let left: Vec<_> = left.flatten().collect();
    if !left.is_empty() {
        ctx.commands.preview(Batch(left));
    }
}
