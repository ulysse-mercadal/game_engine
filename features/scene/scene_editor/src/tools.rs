//! The tools of the view, and their buttons in the toolbar.

use editor_api::egui::{Key, Ui};
use editor_api::ui_kit::{Icon, tool_toggle};
use editor_api::{ActionContext, ToolbarPart};
use engine_api::Extensions;
use scene_editor_types::{SELECT, ToolContext, ToolSettings, ViewTools};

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
        let settings = ctx.session.get_or_default::<ToolSettings>();
        let can_use_keys = !ui.ctx().text_edit_focused();
        for tool in &tools {
            let is_current = settings.tool == tool.id;
            let name = match tool.key {
                Some(key) => format!("{} ({})", tool.label, key.symbol_or_name()),
                None => tool.label.to_owned(),
            };
            let button = tool_toggle(ui, tool.icon, tool.label, is_current).on_hover_text(name);
            let is_pressed =
                |key| ui.input(|input| input.key_pressed(key) && input.modifiers.is_none());
            let has_key = can_use_keys && tool.key.is_some_and(is_pressed);
            if button.clicked() || has_key {
                settings.tool = tool.id.to_owned();
            }
        }
    }
}

/// Selecting, then what plugins add.
fn all(extensions: &Extensions) -> Vec<Tool> {
    let added = extensions.get::<ViewTools>().filter_map(|tool| {
        tool.call(|tool| {
            let description = Tool {
                id: tool.id(),
                label: tool.label(),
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
        label: "Sélectionner",
        icon: Icon::Select,
        key: Some(Key::Q),
    };
    let added = added.into_iter().map(|(_, tool)| tool);
    std::iter::once(select).chain(added).collect()
}

/// Lets the user work with the current tool. Returns whether the mouse is for it.
pub fn use_current(ui: &mut Ui, extensions: &Extensions, ctx: &mut ToolContext) -> bool {
    let current = ctx.session.get_or_default::<ToolSettings>().tool.clone();
    let mut tools = extensions.get::<ViewTools>();
    let tool = tools.find(|tool| tool.call(|tool| tool.id()) == Some(&current));
    let is_taken = tool.and_then(|tool| tool.call(|tool| tool.ui(ui, ctx)));
    is_taken.unwrap_or(false)
}
