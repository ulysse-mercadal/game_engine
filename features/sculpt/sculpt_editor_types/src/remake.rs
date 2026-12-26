use editor_api::egui::KeyboardShortcut;
use editor_api::ui_kit::Icon;
use engine_api::Extensions;

engine_api::extension_point! {
    /// What makes the faces of a whole sculpture again.
    pub SculptRemakes("sculpt.remakes"): SculptRemake
}

/// An operation of the workspace of modeling, that the user can also do to a whole sculpture. Its settings are shown as they
/// are there.
#[derive(Clone, Copy, Debug)]
pub struct SculptRemake {
    /// Id of the operation, such as `mesh.symmetrize`.
    pub operation: &'static str,
    pub label: &'static str,
    /// What the user reads on the button below the settings.
    pub button: &'static str,
    pub icon: Icon,
    /// The one with the smallest number comes first.
    pub order: i32,
    /// While the mouse is over the view.
    pub shortcut: Option<KeyboardShortcut>,
}

/// Every operation, the first one to show first.
///
/// # Arguments
///
/// * `extensions` - What the plugins provide.
pub fn sculpt_remakes(extensions: &Extensions) -> Vec<SculptRemake> {
    let all = extensions.get::<SculptRemakes>();
    let mut all: Vec<_> = all.filter_map(|remake| remake.call(|it| *it)).collect();
    all.sort_by_key(|it| (it.order, it.operation));
    all
}
