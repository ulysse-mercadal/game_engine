use crate::settings::{PaintSettings, RADIUS};
use crate::surface::has_uvs;
use crate::target::{Missing, Target};
use editor_api::egui::{ScrollArea, Ui};
use editor_api::ui_kit::{
    Button, ButtonKind, Icon, Number, Property, caption, check_row, choice, color, icon_button,
    number, section, tr, tr_with,
};
use editor_api::{GameState, Panel, PanelContext};
use engine_api::{Assets, Extensions};
use material_editor_types::{ChosenPart, part_names, parts_of, slots};
use paint_editor_types::{Reach, blend_modes, falloffs};
use scene_types::Mesh;

/// Sides that a new image can have.
const SIZES: [u32; 5] = [256, 512, 1024, 2048, 4096];

/// The texture to paint, and how the brush does it.
pub struct BrushPanel;

impl Panel for BrushPanel {
    fn title(&self) -> &str {
        "Brush"
    }

    fn icon(&self) -> Icon {
        Icon::Brush
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let mut settings = ctx.session.remove::<PaintSettings>().unwrap_or_default();
        ScrollArea::vertical().show(ui, |ui| {
            let id = ui.scope_id();
            let target = Target::find(
                ctx.world,
                ctx.selection,
                ctx.session,
                &settings,
                ctx.extensions,
            );
            section(ui, id.with("texture"), tr("Texture"), 0.0, |ui| {
                texture_fields(ui, ctx, &mut settings, target.as_ref());
            });
            let is_color = target.as_ref().is_ok_and(|it| it.part.is_color) || target.is_err();
            section(ui, id.with("brush"), tr("Brush"), 0.0, |ui| {
                brush_fields(ui, ctx.extensions, &mut settings, is_color);
            });
            section(ui, id.with("surface"), tr("On the model"), 0.0, |ui| {
                surface_fields(ui, &mut settings);
            });
        });
        ctx.session.insert(settings);
    }
}

/// The fields to choose the image to paint, or to create it. Nothing can be changed while the game
/// runs, since it would not be undone with the rest when the game stops.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
/// * `settings` - What the user chose to paint with.
/// * `target` - What is painted, or what the user should do first.
fn texture_fields(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    settings: &mut PaintSettings,
    target: Result<&Target, &&'static str>,
) {
    choose_material(ui, ctx);
    choose_part(ui, ctx.extensions, settings);
    let target = match target {
        Ok(target) => target,
        Err(hint) => return caption(ui, hint),
    };
    let assets = ctx.world.resource::<Assets>();
    let lacks_uvs = assets.is_some_and(|assets| {
        let mut meshes = target
            .meshes
            .iter()
            .filter_map(|name| assets.get::<Mesh>(name));
        meshes
            .next()
            .is_some_and(|first| !has_uvs(first) && !meshes.any(has_uvs))
    });
    if lacks_uvs {
        return caption(
            ui,
            tr("This mesh does not say where its texture goes: it has no UV map."),
        );
    }
    match target.image {
        Err(Missing::Image) => {}
        Err(Missing::Pixels) => return caption(ui, tr("The texture is not read.")),
        Ok(_) => return,
    }
    if ctx.game != GameState::Stopped {
        return caption(ui, tr("Stop the game to paint."));
    }
    let names = SIZES.map(|size| size.to_string());
    let names = names.each_ref().map(String::as_str);
    let current = SIZES.iter().position(|size| *size == settings.size);
    let label = tr("Size");
    let field = |ui: &mut Ui| choice(ui, label, current.map(|it| names[it]), &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        settings.size = SIZES[chosen];
    }
    ui.add_space(4.0);
    let button = Button::new(tr("Create the texture")).icon(Icon::Add);
    if button.kind(ButtonKind::Main).wide().show(ui).clicked()
        && let Some(change) = target.create_image(ctx.world, settings.size)
    {
        ctx.commands.run(tr("Create the texture"), change);
    }
}

/// The field to choose which material to paint, for an object that has several.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
fn choose_material(ui: &mut Ui, ctx: &mut PanelContext) {
    let Some(object) = ctx.selection.main() else {
        return;
    };
    let parts = parts_of(ctx.world, object);
    if parts.len() < 2 {
        return;
    }
    let names = part_names(&parts);
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let chosen = ctx.session.get_or_default::<ChosenPart>();
    let current = names[chosen.of(object, names.len())];
    let label = tr("Material");
    let field = |ui: &mut Ui| choice(ui, label, Some(current), &names);
    if let Some(index) = Property::new(label).show(ui, field).0 {
        chosen.choose(object, index);
    }
}

/// The field to choose which image of the material to paint.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `extensions` - What the plugins bring to the editor.
/// * `settings` - What the user chose to paint with.
fn choose_part(ui: &mut Ui, extensions: &Extensions, settings: &mut PaintSettings) {
    let all = slots(extensions);
    let mut parts = Vec::new();
    for slot in &all {
        let of_slot = (0..).zip(slot.parts);
        parts.extend(of_slot.map(|(index, part)| (slot.id, index, tr(part.label))));
    }
    let names: Vec<_> = parts.iter().map(|(_, _, name)| *name).collect();
    let is_current =
        |(slot, part, _): &(&str, usize, &str)| *slot == settings.slot && *part == settings.part;
    let current = parts.iter().position(is_current).unwrap_or(0);
    let label = tr("Painted");
    let field = |ui: &mut Ui| choice(ui, label, names.get(current).copied(), &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        let (slot, part, _) = parts[chosen];
        settings.slot = slot.to_owned();
        settings.part = part;
    }
}

/// The settings of the current brush.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `extensions` - What the plugins bring to the editor.
/// * `settings` - What the user chose to paint with.
/// * `is_color` - Whether the image has colors, rather than levels.
fn brush_fields(
    ui: &mut Ui,
    extensions: &Extensions,
    settings: &mut PaintSettings,
    is_color: bool,
) {
    let Some(kind) = settings.kind(extensions) else {
        return caption(ui, tr("No plugin has a brush."));
    };
    if kind.has_color {
        match is_color {
            true => color_fields(ui, settings),
            false => level_fields(ui, settings),
        }
    }
    let mut values = settings.values(&kind);
    let level = Number {
        range: 0.0..=1.0,
        has_gauge: true,
        ..Number::default()
    };
    let circle = Number {
        range: f64::from(*RADIUS.start())..=f64::from(*RADIUS.end()),
        decimals: 0,
        speed: 1.0,
        unit: "px",
        ..Number::default()
    };
    if kind.reach == Reach::Circle {
        number_field(ui, tr("Radius"), &mut settings.radius, &circle);
    }
    number_field(ui, tr("Strength"), &mut values.strength, &level);
    if kind.reach == Reach::Area {
        number_field(ui, tr("Tolerance"), &mut settings.tolerance, &level);
    }
    if kind.has_color {
        let modes = blend_modes(extensions).into_iter();
        let modes = modes.map(|mode| (mode.id, mode.label));
        choose(
            ui,
            tr("Blending"),
            &modes.collect::<Vec<_>>(),
            &mut values.blend,
        );
    }
    if kind.reach == Reach::Circle {
        let shapes = falloffs(extensions).into_iter();
        let shapes = shapes.map(|shape| (shape.id, shape.label));
        choose(
            ui,
            tr("Falloff"),
            &shapes.collect::<Vec<_>>(),
            &mut values.falloff,
        );
        let spacing = Number {
            range: 0.01..=5.0,
            ..Number::default()
        };
        number_field(ui, tr("Spacing"), &mut values.spacing, &spacing);
        if kind.builds_up.is_none() {
            check_field(ui, tr("Accumulate"), &mut values.builds_up);
        }
    }
    if values != settings.values(&kind) {
        *settings.values_mut(&kind) = values;
    }
    if kind.has_source {
        caption(ui, tr("Ctrl + click chooses the place to copy."));
    }
}

/// The two colors, and the button to swap them.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `settings` - What the user chose to paint with.
fn color_fields(ui: &mut Ui, settings: &mut PaintSettings) {
    let labels = [tr("Color"), tr("Other color")];
    for (label, value) in labels.into_iter().zip(&mut settings.colors) {
        let edited = Property::new(label)
            .show(ui, |ui| color(ui, label, *value))
            .0;
        if let Some(edited) = edited {
            *value = edited.value;
        }
    }
    if swap_button(ui) {
        settings.colors.reverse();
    }
}

/// The two levels, to paint something that is not a color, such as how rough a surface is.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `settings` - What the user chose to paint with.
fn level_fields(ui: &mut Ui, settings: &mut PaintSettings) {
    let level = Number {
        range: 0.0..=1.0,
        has_gauge: true,
        ..Number::default()
    };
    let labels = [tr("Value"), tr("Other value")];
    for (label, value) in labels.into_iter().zip(&mut settings.levels) {
        number_field(ui, label, value, &level);
    }
    if swap_button(ui) {
        settings.levels.reverse();
    }
}

/// Whether the user just swapped the two colors.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
fn swap_button(ui: &mut Ui) -> bool {
    let name = tr("Swap");
    let field = |ui: &mut Ui| icon_button(ui, Icon::Swap, name).clicked();
    Property::new(name).show(ui, field).0
}

/// How the brush follows the model.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `settings` - What the user chose to paint with.
fn surface_fields(ui: &mut Ui, settings: &mut PaintSettings) {
    for (axis, is_on) in ["X", "Y", "Z"].into_iter().zip(&mut settings.symmetry) {
        check_field(ui, &tr_with("Symmetry {axis}", &[("axis", &axis)]), is_on);
    }
    check_field(ui, tr("Occlusion"), &mut settings.skips_hidden);
    check_field(ui, tr("Front only"), &mut settings.skips_back);
    check_field(ui, tr("Soft sides"), &mut settings.fades_sides);
    let mut margin = settings.margin as f32;
    let options = Number {
        range: 0.0..=64.0,
        decimals: 0,
        speed: 0.2,
        unit: "px",
        ..Number::default()
    };
    number_field(ui, tr("Margin"), &mut margin, &options);
    settings.margin = margin.round() as u32;
}

/// A line with a number.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `label` - Its name, in the language of the user.
/// * `value` - The number, which the user can change.
/// * `options` - Its limits and its unit.
fn number_field(ui: &mut Ui, label: &str, value: &mut f32, options: &Number) {
    let field = |ui: &mut Ui| number(ui, label, f64::from(*value), options);
    if let Some(edited) = Property::new(label).show(ui, field).0 {
        *value = edited.value as f32;
    }
}

/// A line with a box to check.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `label` - Its name, in the language of the user.
/// * `value` - Whether it is checked. The user can change it.
fn check_field(ui: &mut Ui, label: &str, value: &mut bool) {
    if Property::new(label)
        .show(ui, |ui| check_row(ui, label, *value))
        .0
    {
        *value = !*value;
    }
}

/// A line with a menu to choose one of several things.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `label` - Its name, in the language of the user.
/// * `all` - The id and the name of each one.
/// * `id` - The one that is chosen. The user can change it.
fn choose(ui: &mut Ui, label: &str, all: &[(&'static str, &'static str)], id: &mut String) {
    let names: Vec<_> = all.iter().map(|(_, label)| tr(label)).collect();
    let current = all.iter().position(|(known, _)| known == id).unwrap_or(0);
    let field = |ui: &mut Ui| choice(ui, label, names.get(current).copied(), &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        *id = all[chosen].0.to_owned();
    }
}
