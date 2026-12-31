use crate::actions::CreateTexture;
use crate::settings::{BrushValues, PaintSettings};
use crate::surface::has_uvs;
use crate::target::{Missing, Target};
use editor_api::egui::{ScrollArea, Ui};
use editor_api::ui_kit::{
    Block, Button, ButtonKind, ColorPair, Fold, Icon, Number, PairChange, Property, SEPARATOR,
    axis_toggles, beside, caption, check_row, choice, icon_button, number, size, tr,
};
use editor_api::{GameState, Panel, PanelContext, WorldView};
use engine_api::{Assets, Extensions};
use material_editor_types::{ChosenPart, part_names, parts_of, slots};
use paint_editor_types::{BrushKind, RADIUS, Reach, blend_modes, falloffs};
use scene_types::Mesh;

/// The id and the name of something to choose.
type Named = (&'static str, &'static str);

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
            texture_fields(ui, ctx, &mut settings, target.as_ref());
            ui.add_space(6.0);
            let is_color = target.as_ref().is_ok_and(|it| it.part.is_color) || target.is_err();
            let brush = Block::new(id.with("brush"), Icon::Brush, tr("Brush"));
            brush.show(ui, |ui| {
                brush_fields(ui, ctx.extensions, &mut settings, is_color);
            });
            ui.add_space(6.0);
            let surface = Block::new(id.with("surface"), Icon::Mesh, tr("On the model"));
            surface.show(ui, |ui| {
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
    if lacks_uvs(ctx.world, target) {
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
    creation_fields(ui, ctx, settings);
}

/// Whether no mesh of the target says where its texture goes. A mesh that is not read yet does
/// not count. `false` if none is read.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `target` - What is painted.
fn lacks_uvs(world: WorldView, target: &Target) -> bool {
    let Some(assets) = world.resource::<Assets>() else {
        return false;
    };
    let names = target.meshes.iter();
    let mut meshes = names.filter_map(|name| assets.get::<Mesh>(name));
    let first = meshes.next();
    first.is_some_and(|first| !has_uvs(first) && !meshes.any(has_uvs))
}

/// The fields to create the texture of a part that has none.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
/// * `settings` - What the user chose to paint with.
fn creation_fields(ui: &mut Ui, ctx: &mut PanelContext, settings: &mut PaintSettings) {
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
    if button.kind(ButtonKind::Main).wide().show(ui).clicked() {
        ctx.commands.act(&CreateTexture {
            size: settings.size,
            ..CreateTexture::default()
        });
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
    let summary = stroke_summary(extensions, &kind, &values);
    let stroke = Fold::new(ui.scope_id().with("stroke"), tr("Stroke"));
    if !summary.is_empty() {
        stroke.closed(&summary).show(ui, |ui| {
            stroke_fields(ui, extensions, &kind, &mut values);
        });
    }
    if values != settings.values(&kind) {
        *settings.values_mut(&kind) = values;
    }
    if kind.has_source {
        caption(ui, tr("Ctrl + click chooses the place to copy."));
    }
}

/// How the marks of a stroke mix with the image and follow each other.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `extensions` - What the plugins bring to the editor.
/// * `kind` - The current brush.
/// * `values` - What the user chose for it.
fn stroke_fields(ui: &mut Ui, extensions: &Extensions, kind: &BrushKind, values: &mut BrushValues) {
    if kind.has_color {
        let modes = blend_names(extensions);
        choose(ui, tr("Blending"), &modes, &mut values.blend);
    }
    if kind.reach == Reach::Circle {
        let shapes = falloff_names(extensions);
        choose(ui, tr("Falloff"), &shapes, &mut values.falloff);
        let spacing = Number {
            range: 0.01..=5.0,
            ..Number::default()
        };
        number_field(ui, tr("Spacing"), &mut values.spacing, &spacing);
        if kind.builds_up.is_none() {
            check_field(ui, tr("Accumulate"), &mut values.builds_up);
        }
    }
}

/// What these settings are, for when they are not shown. Empty for a brush that has none.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
/// * `kind` - The current brush.
/// * `values` - What the user chose for it.
fn stroke_summary(extensions: &Extensions, kind: &BrushKind, values: &BrushValues) -> String {
    let name = |all: Vec<Named>, id: &str| {
        let chosen = all.iter().find(|(known, _)| *known == id).or(all.first());
        chosen.map(|(_, label)| tr(label).to_owned())
    };
    let is_circle = kind.reach == Reach::Circle;
    let texts = [
        kind.has_color
            .then(|| name(blend_names(extensions), &values.blend))
            .flatten(),
        is_circle
            .then(|| name(falloff_names(extensions), &values.falloff))
            .flatten(),
        is_circle.then(|| format!("{:.2}", values.spacing)),
        (is_circle && values.builds_up && kind.builds_up.is_none())
            .then(|| tr("Accumulate").to_owned()),
    ];
    texts
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(SEPARATOR)
}

/// The id and the name of each way to mix two colors.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
fn blend_names(extensions: &Extensions) -> Vec<Named> {
    let modes = blend_modes(extensions).into_iter();
    modes.map(|mode| (mode.id, mode.label)).collect()
}

/// The id and the name of each shape of the edge of a brush.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
fn falloff_names(extensions: &Extensions) -> Vec<Named> {
    let shapes = falloffs(extensions).into_iter();
    shapes.map(|shape| (shape.id, shape.label)).collect()
}

/// The two colors, and the button to swap them.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `settings` - What the user chose to paint with.
fn color_fields(ui: &mut Ui, settings: &mut PaintSettings) {
    let label = tr("Color");
    let pair = ColorPair {
        names: [label, tr("Other color")],
        swap: tr("Swap"),
        values: settings.colors,
    };
    match Property::new(label).show(ui, |ui| pair.show(ui)).0 {
        Some(PairChange::Color(index, edited)) => settings.colors[index] = edited.value,
        Some(PairChange::Swap(written)) => {
            settings.colors[0] = written.unwrap_or(settings.colors[0]);
            settings.colors.reverse();
        }
        None => {}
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
    let [value, other] = settings.levels.map(f64::from);
    let label = tr("Value");
    let other_label = tr("Other value");
    let half = (ui.available_width() - size::LABEL) / 2.0;
    let field = |ui: &mut Ui| {
        beside(
            ui,
            half,
            |ui| number(ui, label, value, &level),
            |ui| {
                let is_swapped = icon_button(ui, Icon::Swap, tr("Swap")).clicked();
                (is_swapped, number(ui, other_label, other, &level))
            },
        )
    };
    let (first, (is_swapped, second)) = Property::new(label).show(ui, field).0;
    for (level, edited) in settings.levels.iter_mut().zip([first, second]) {
        if let Some(edited) = edited {
            *level = edited.value as f32;
        }
    }
    if is_swapped {
        settings.levels.reverse();
    }
}

/// How the brush follows the model.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `settings` - What the user chose to paint with.
fn surface_fields(ui: &mut Ui, settings: &mut PaintSettings) {
    let label = tr("Symmetry");
    let field = |ui: &mut Ui| axis_toggles(ui, label, settings.symmetry.map(Some));
    if let Some(axis) = Property::new(label).show(ui, field).0 {
        settings.symmetry[axis] = !settings.symmetry[axis];
    }
    let hidden = [
        (tr("What is hidden"), &mut settings.skips_hidden),
        (tr("The back"), &mut settings.skips_back),
    ];
    let texts = hidden.iter().filter(|(_, is_on)| **is_on);
    let texts: Vec<_> = texts.map(|(label, _)| *label).collect();
    let summary = match texts.is_empty() {
        true => tr("Nothing").to_owned(),
        false => texts.join(SEPARATOR),
    };
    let group = Fold::new(ui.scope_id().with("skipped"), tr("Do not paint"));
    group.closed(&summary).show(ui, |ui| {
        for (label, is_on) in hidden {
            check_field(ui, label, is_on);
        }
    });
    let margin = format!("{} px", settings.margin);
    let summary = match settings.fades_sides {
        true => format!("{}{SEPARATOR}{margin}", tr("Soft")),
        false => margin,
    };
    let group = Fold::new(ui.scope_id().with("edges"), tr("Edges of the paint"));
    group
        .closed(&summary)
        .show(ui, |ui| edge_fields(ui, settings));
}

/// How the paint ends at the edges of what the model shows.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `settings` - What the user chose to paint with.
fn edge_fields(ui: &mut Ui, settings: &mut PaintSettings) {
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
fn choose(ui: &mut Ui, label: &str, all: &[Named], id: &mut String) {
    let names: Vec<_> = all.iter().map(|(_, label)| tr(label)).collect();
    let current = all.iter().position(|(known, _)| known == id).unwrap_or(0);
    let field = |ui: &mut Ui| choice(ui, label, names.get(current).copied(), &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        *id = all[chosen].0.to_owned();
    }
}
