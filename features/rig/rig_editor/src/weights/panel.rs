use super::settings::WeightSettings;
use super::target::{Missing, Target};
use editor_api::egui::{ScrollArea, Ui};
use editor_api::ui_kit::{
    Button, ButtonKind, Icon, Number, Property, caption, check_row, choice, number, section, tr,
};
use editor_api::{GameState, Panel, PanelContext};
use engine_api::Extensions;
use modeling_editor_types::MakeMeshEditable;
use paint_editor_types::{RADIUS, falloffs};

/// The bone to paint, and how the brush does it.
pub struct WeightsPanel;

impl Panel for WeightsPanel {
    fn title(&self) -> &str {
        "Weights"
    }

    fn icon(&self) -> Icon {
        Icon::Bone
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let mut settings = ctx.session.remove::<WeightSettings>().unwrap_or_default();
        ScrollArea::vertical().show(ui, |ui| {
            let id = ui.scope_id();
            section(ui, id.with("bone"), tr("Bone"), 0.0, |ui| {
                bone_field(ui, ctx, &mut settings);
            });
            section(ui, id.with("brush"), tr("Brush"), 0.0, |ui| {
                brush_fields(ui, ctx.extensions, &mut settings);
            });
            section(ui, id.with("options"), tr("On the model"), 0.0, |ui| {
                check_field(ui, tr("Symmetry"), &mut settings.is_symmetric);
                check_field(ui, tr("Visible only"), &mut settings.skips_hidden);
                check_field(ui, tr("Normalize"), &mut settings.keeps_sum);
            });
        });
        ctx.session.insert(settings);
    }
}

/// Lets the user choose a bone, or says why there is none.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `ctx` - What is selected.
/// * `settings` - Remembers the bone.
fn bone_field(ui: &mut Ui, ctx: &mut PanelContext, settings: &mut WeightSettings) {
    let target = match Target::find(ctx.world, ctx.selection.main(), settings) {
        Ok(target) => target,
        Err(missing) => return missing_field(ui, ctx, missing),
    };
    let names = target.bones.iter().map(|bone| bone.name.as_str());
    let names: Vec<_> = names.collect();
    let label = tr("Bone");
    let field = |ui: &mut Ui| choice(ui, label, Some(&target.bone), &names);
    let Some(chosen) = Property::new(label).show(ui, field).0 else {
        return;
    };
    settings.bone = names[chosen].to_owned();
    let bone = target.entity_of(ctx.world, names[chosen]);
    let shown = std::iter::once(target.object).chain(bone);
    ctx.selection.select_all(shown);
}

/// Says why nothing can be painted, with a button if one can help.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `ctx` - Where changes go.
/// * `missing` - The reason.
fn missing_field(ui: &mut Ui, ctx: &mut PanelContext, missing: Missing) {
    caption(ui, missing.help());
    let Missing::Editable(object) = missing else {
        return;
    };
    if ctx.game != GameState::Stopped {
        return;
    }
    let label = tr("Make the mesh editable");
    let button = Button::new(label).kind(ButtonKind::Main).wide();
    if button.show(ui).clicked() {
        ctx.commands.act(&MakeMeshEditable {
            object: Some(object),
        });
    }
}

/// What the brush does.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `extensions` - Has the brushes and their shapes.
/// * `settings` - What the user chose.
fn brush_fields(ui: &mut Ui, extensions: &Extensions, settings: &mut WeightSettings) {
    let Some(kind) = settings.kind(extensions) else {
        return caption(ui, tr("No plugin has a brush."));
    };
    let level = Number {
        range: 0.0..=1.0,
        has_gauge: true,
        ..Number::default()
    };
    let size = Number {
        range: f64::from(*RADIUS.start())..=f64::from(*RADIUS.end()),
        decimals: 0,
        speed: 1.0,
        unit: "px",
        ..Number::default()
    };
    if kind.has_weight {
        number_field(ui, tr("Weight"), &mut settings.weight, &level);
    }
    number_field(ui, tr("Radius"), &mut settings.radius, &size);
    number_field(ui, tr("Strength"), &mut settings.strength, &level);
    falloff_field(ui, extensions, &mut settings.falloff);
    if kind.builds_up.is_none() {
        check_field(ui, tr("Accumulate"), &mut settings.builds_up);
    }
}

/// Lets the user choose how the brush gets weaker from its center.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `extensions` - Has the shapes.
/// * `id` - The one of the shape, empty for the first one.
fn falloff_field(ui: &mut Ui, extensions: &Extensions, id: &mut String) {
    let all = falloffs(extensions);
    let names: Vec<_> = all.iter().map(|shape| tr(shape.label)).collect();
    let current = all.iter().position(|shape| shape.id == *id).unwrap_or(0);
    let label = tr("Falloff");
    let field = |ui: &mut Ui| choice(ui, label, names.get(current).copied(), &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        *id = all[chosen].id.to_owned();
    }
}

/// A number that the user can change.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `label` - Its name.
/// * `value` - The number.
/// * `options` - Its limits.
fn number_field(ui: &mut Ui, label: &str, value: &mut f32, options: &Number) {
    let field = |ui: &mut Ui| number(ui, label, f64::from(*value), options);
    if let Some(edited) = Property::new(label).show(ui, field).0 {
        *value = edited.value as f32;
    }
}

/// Something that the user turns on and off.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `label` - Its name.
/// * `value` - Whether it is on.
fn check_field(ui: &mut Ui, label: &str, value: &mut bool) {
    let field = |ui: &mut Ui| check_row(ui, label, *value);
    if Property::new(label).show(ui, field).0 {
        *value = !*value;
    }
}
