use editor_api::egui::KeyboardShortcut;
use editor_api::ui_kit::Icon;
use engine_api::Extensions;
use sculpt_types::{SpreadMade, SpreadWays};

engine_api::extension_point! {
    /// What grows from the place that the user points at, as far as the mouse goes.
    pub SculptSpreads("sculpt.spreads"): SculptSpread
}

/// A way to protect vertices or to put faces in a group, from a place of the surface.
#[derive(Clone, Copy, Debug)]
pub struct SculptSpread {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    /// What it does, in a few words.
    pub help: &'static str,
    pub icon: Icon,
    /// The one with the smallest number comes first.
    pub order: i32,
    /// Starts it at the place of the mouse, that it then follows until a click.
    pub shortcut: Option<KeyboardShortcut>,
    pub made: SpreadMade,
    pub ways: SpreadWays,
    /// Whether what [`ways`](Self::ways) gives are lengths.
    pub is_length: bool,
}

/// Every spread, the first one to show first.
///
/// # Arguments
///
/// * `extensions` - What the plugins provide.
pub fn sculpt_spreads(extensions: &Extensions) -> Vec<SculptSpread> {
    let all = extensions.get::<SculptSpreads>();
    let mut all: Vec<_> = all.filter_map(|spread| spread.call(|it| *it)).collect();
    all.sort_by_key(|it| (it.order, it.id));
    all
}
