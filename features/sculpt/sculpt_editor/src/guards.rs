use crate::actions::unknown;
use crate::brush_panel::{number_field, switch};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use editor_api::ActionError;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Number, Property, SEPARATOR, choice, tr, tr_with};
use engine_api::Extensions;
use sculpt_editor_types::{GuardValue, SculptGuardKind, sculpt_guards};
use sculpt_types::Guard;

/// Something that keeps a part of the surface as it is.
#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct GuardInUse {
    /// `sculpt.same_part` or `sculpt.same_group`: only the part of the mesh, or the group of faces, where the stroke
    /// starts. `sculpt.mesh_borders` or `sculpt.group_borders`: what is close to them stays. `sculpt.hollows` or
    /// `sculpt.bumps`: these stay. `sculpt.same_side`: only what looks the same way as where the stroke starts.
    /// `sculpt.to_user`: only what looks toward `eye`, that it needs. Other plugins can add more.
    pub guard: String,
    /// Its number: how many edges from the borders, or an angle in degrees. Those without one take 0.
    pub value: f32,
}

impl GuardInUse {
    /// A guard as the user finds it first.
    ///
    /// # Arguments
    ///
    /// * `kind` - The guard.
    fn new(kind: &SculptGuardKind) -> Self {
        Self {
            guard: kind.id.to_owned(),
            value: kind.value.map_or(0.0, |value| value.start),
        }
    }

    /// What the plugins say about it. `None` if none of them has it.
    ///
    /// # Arguments
    ///
    /// * `known` - The guards that there are.
    fn kind<'a>(&self, known: &'a [SculptGuardKind]) -> Option<&'a SculptGuardKind> {
        known.iter().find(|kind| kind.id == self.guard)
    }

    /// Whether a plugin still has it.
    ///
    /// # Arguments
    ///
    /// * `known` - The guards that there are.
    pub fn is_in(&self, known: &[SculptGuardKind]) -> bool {
        self.kind(known).is_some()
    }

    /// Whether an action can use it.
    ///
    /// # Arguments
    ///
    /// * `known` - The guards that there are.
    ///
    /// # Errors
    ///
    /// Fails if no plugin has it, or if its number is out of its limits.
    pub fn check(&self, known: &[SculptGuardKind]) -> Result<(), ActionError> {
        let Some(kind) = self.kind(known) else {
            let ids: Vec<_> = known.iter().map(|kind| kind.id).collect();
            return Err(unknown(&self.guard, &ids));
        };
        let Some(GuardValue { limits, .. }) = kind.value else {
            return Ok(());
        };
        let [lowest, highest] = limits;
        if (lowest..=highest).contains(&self.value) {
            return Ok(());
        }
        Err(ActionError::new(tr_with(
            "The number of `{guard}` goes from {lowest} to {highest}",
            &[
                ("guard", &self.guard),
                ("lowest", &lowest),
                ("highest", &highest),
            ],
        )))
    }
}

/// What a stroke needs to know about its guards. Those that no plugin has are left out.
///
/// # Arguments
///
/// * `known` - The guards that there are.
/// * `used` - What the user turned on.
pub fn guards_of(known: &[SculptGuardKind], used: &[GuardInUse]) -> Vec<Guard> {
    let guards = used.iter().filter_map(|used| {
        let kind = used.kind(known)?;
        Some(Guard {
            effect: kind.effect,
            value: used.value,
        })
    });
    guards.collect()
}

/// Lets the user choose what the brushes leave as it is.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `extensions` - Has the guards.
/// * `used` - What the user turned on.
pub fn fields(ui: &mut Ui, extensions: &Extensions, used: &mut Vec<GuardInUse>) {
    let all = sculpt_guards(extensions);
    for kinds in all.chunk_by(|a, b| a.family.id == b.family.id) {
        if let Some(label) = kinds[0].family.choice {
            choice_field(ui, tr(label), kinds, used);
            continue;
        }
        for kind in kinds {
            let is_on = is_used(used, kind);
            if switch(ui, tr(kind.label), is_on) {
                turn(used, kind, !is_on);
            }
            value_field(ui, kind, used);
        }
    }
}

/// What the block of the guards says while it is closed.
///
/// # Arguments
///
/// * `extensions` - Has the guards.
/// * `used` - What the user turned on.
pub fn summary(extensions: &Extensions, used: &[GuardInUse]) -> String {
    let all = sculpt_guards(extensions);
    let used = all.iter().filter(|kind| is_used(used, kind));
    let names: Vec<_> = used.map(|it| tr(it.label)).collect();
    match names.is_empty() {
        true => tr("No").to_owned(),
        false => names.join(SEPARATOR),
    }
}

/// Whether the user turned a guard on.
///
/// # Arguments
///
/// * `used` - What they turned on.
/// * `kind` - The guard.
fn is_used(used: &[GuardInUse], kind: &SculptGuardKind) -> bool {
    used.iter().any(|it| it.guard == kind.id)
}

/// Guards that the user chooses between.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `label` - What the choice is.
/// * `kinds` - The guards.
/// * `used` - What the user turned on.
fn choice_field(ui: &mut Ui, label: &str, kinds: &[SculptGuardKind], used: &mut Vec<GuardInUse>) {
    let names = kinds.iter().map(|kind| tr(kind.label));
    let names: Vec<_> = [tr("No")].into_iter().chain(names).collect();
    let current = kinds
        .iter()
        .position(|kind| is_used(used, kind))
        .map_or(0, |index| index + 1);
    let field = |ui: &mut Ui| choice(ui, label, Some(names[current]), &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        for (index, kind) in (1..).zip(kinds) {
            turn(used, kind, index == chosen);
        }
    }
    for kind in kinds {
        value_field(ui, kind, used);
    }
}

/// The number of a guard that is on.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `kind` - The guard.
/// * `used` - What the user turned on.
fn value_field(ui: &mut Ui, kind: &SculptGuardKind, used: &mut [GuardInUse]) {
    let own = used.iter_mut().find(|it| it.guard == kind.id);
    let Some((value, own)) = kind.value.zip(own) else {
        return;
    };
    let [lowest, highest] = value.limits.map(f64::from);
    let options = Number {
        range: lowest..=highest,
        decimals: 0,
        speed: 0.2,
        unit: value.unit,
        ..Number::default()
    };
    ui.push_id(kind.id, |ui| {
        number_field(ui, tr(value.label), &mut own.value, &options);
    });
}

/// Turns a guard on or off.
///
/// # Arguments
///
/// * `used` - What the user turned on.
/// * `kind` - The guard.
/// * `is_on` - Whether it is on then.
fn turn(used: &mut Vec<GuardInUse>, kind: &SculptGuardKind, is_on: bool) {
    match (is_used(used, kind), is_on) {
        (false, true) => used.push(GuardInUse::new(kind)),
        (true, false) => used.retain(|it| it.guard != kind.id),
        _ => {}
    }
}
