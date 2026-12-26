use engine_api::Extensions;
use glam::Vec3;
use sculpt_types::PivotInput;

engine_api::extension_point! {
    /// Where the pivot of a sculpture can be.
    pub SculptPivots("sculpt.pivots"): SculptPivotKind
}

/// A place that follows the sculpture. It is turned and resized around it.
#[derive(Clone, Copy, Debug)]
pub struct SculptPivotKind {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    /// The one with the smallest number comes first.
    pub order: i32,
    /// The place, in the space of the mesh. `None` if there is none, such as the border of a mask that is empty.
    pub place: fn(&PivotInput) -> Option<Vec3>,
}

/// Every place, the first one to show first.
///
/// # Arguments
///
/// * `extensions` - What the plugins provide.
pub fn sculpt_pivots(extensions: &Extensions) -> Vec<SculptPivotKind> {
    let all = extensions.get::<SculptPivots>();
    let mut all: Vec<_> = all.filter_map(|pivot| pivot.call(|it| *it)).collect();
    all.sort_by_key(|it| (it.order, it.id));
    all
}
