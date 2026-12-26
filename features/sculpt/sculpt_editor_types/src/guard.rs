use engine_api::Extensions;
use sculpt_types::GuardEffect;

engine_api::extension_point! {
    /// What can keep a part of the surface from the brushes.
    pub SculptGuards("sculpt.guards"): SculptGuardKind
}

/// Something that the user can turn on to keep a part of the surface as it is.
#[derive(Clone, Copy, Debug)]
pub struct SculptGuardKind {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    pub family: GuardFamily,
    /// The one with the smallest number comes first in its family.
    pub order: i32,
    /// The number that the user can change, if there is one.
    pub value: Option<GuardValue>,
    pub effect: GuardEffect,
}

/// Guards that are shown one below the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuardFamily {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    /// The one with the smallest number comes first.
    pub order: i32,
    /// The name of the choice between them, if the user turns on only one because they do the opposite of each other.
    pub choice: Option<&'static str>,
}

/// A number of a guard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GuardValue {
    pub label: &'static str,
    pub unit: &'static str,
    /// The lowest and the highest one.
    pub limits: [f32; 2],
    /// The one that the user finds first.
    pub start: f32,
}

/// Every guard, by family, the first one to show first.
///
/// # Arguments
///
/// * `extensions` - What the plugins provide.
pub fn sculpt_guards(extensions: &Extensions) -> Vec<SculptGuardKind> {
    let all = extensions.get::<SculptGuards>();
    let mut all: Vec<_> = all.filter_map(|guard| guard.call(|it| *it)).collect();
    all.sort_by_key(|it| (it.family.order, it.family.id, it.order, it.id));
    all
}
