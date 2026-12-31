use crate::cloth_panel;
use crate::filter_settings::Filtered;
use crate::guards;
use crate::plane;
use crate::settings::{BrushSettings, Held, SculptSettings, color_modes};
use crate::stroke_panel::{
    measure_fields, pen_fields, pen_summary, radius_field, trail_fields, trail_summary,
};
use crate::symmetry_panel;
use crate::target::{Missing, Target};
use crate::texture::{BrushImages, reads_texture};
use crate::texture_panel;
use crate::trail::Method;
use asset_editor_types::FileChoices;
use editor_api::egui::{Pos2, ScrollArea, Sense, Shape, Stroke, Ui, vec2};
use editor_api::ui_kit::{
    Block, Button, ButtonKind, ColorPair, Icon, Number, PairChange, Property, Theme, caption,
    check_row, choice, number, segments, tr,
};
use editor_api::{GameState, Panel, PanelContext};
use engine_api::Extensions;
use modeling_editor_types::MakeMeshEditable;
use paint_editor_types::{FalloffShape, falloffs};
use sculpt_editor_types::{AreaTool, DetailUse, OwnSetting, OwnUnit, PlaneUse, SculptBrushKind};
use sculpt_types::{Footprint, Mark, Reach, SculptSymmetry, SpreadMade};

/// The settings of the current brush.
pub struct BrushPanel;

impl Panel for BrushPanel {
    fn title(&self) -> &str {
        "Brush"
    }

    fn icon(&self) -> Icon {
        Icon::Brush
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        if let Err(missing) = Target::find(ctx.world, ctx.selection.main()) {
            missing_field(ui, ctx, missing);
        }
        let object = ctx.selection.main();
        let settings = ctx.session.get_or_default::<SculptSettings>();
        if let Some(tool) = settings.held_area(ctx.extensions) {
            return area_fields(ui, &tool, settings);
        }
        if let Held::Filter(filtered) = settings.held
            && let Some(filter) = settings.held_filter(ctx.extensions)
        {
            let id = ui.scope_id().with("filter");
            Block::new(id, filtered.icon(), tr(filtered.title())).show(ui, |ui| {
                caption(ui, tr(filter.help));
                let filters = settings.filter_mut(filtered);
                filters.fields(ui, ctx.extensions, &filter);
                if filtered == Filtered::Color {
                    color_pair(ui, settings);
                }
                if filter.uses_pivot {
                    settings.pivot.field(ui, ctx.extensions, object);
                }
            });
            return;
        }
        if let Some(spread) = settings.held_spread(ctx.extensions) {
            let id = ui.scope_id().with("spread");
            Block::new(id, Icon::Spread, tr("Extend from a place")).show(ui, |ui| {
                caption(ui, tr(spread.help));
                settings.spread.fields(ui, ctx.extensions, &spread);
                if spread.made != SpreadMade::SameGroup {
                    symmetry_panel::axes(ui, tr("Mirror"), &mut settings.symmetry.mirror);
                }
            });
            return;
        }
        if let Held::Transform(tool) = settings.held {
            let id = ui.scope_id().with("transform");
            Block::new(id, tool.icon(), tr(tool.label())).show(ui, |ui| {
                caption(ui, tr("Moves what the mask leaves free"));
                settings.pivot.field(ui, ctx.extensions, object);
                settings.transform_axes.field(ui);
                symmetry_panel::axes(ui, tr("Mirror"), &mut settings.symmetry.mirror);
            });
            return;
        }
        let Some(kind) = settings.kind(ctx.extensions) else {
            return caption(ui, tr("No plugin has a brush."));
        };
        let image = settings.of(&kind).texture.image;
        let files = FileChoices::read(ui, ctx, [&*image]);
        let images = ctx.session.get_or_default::<BrushImages>();
        let is_broken = images.find(ctx.world, &image).is_broken();
        let settings = ctx.session.get_or_default::<SculptSettings>();
        ScrollArea::vertical().show(ui, |ui| {
            let id = ui.scope_id();
            let title = tr(kind.label);
            Block::new(id.with("brush"), kind.icon, title).show(ui, |ui| {
                caption(ui, tr(kind.help));
                brush_fields(ui, &kind, settings);
            });
            if kind.uses_color {
                Block::new(id.with("color"), Icon::Eyedropper, tr("Color")).show(ui, |ui| {
                    color_fields(ui, ctx.extensions, &kind, settings);
                });
            }
            if kind.detail == DetailUse::Only {
                Block::new(id.with("detail"), Icon::Grid, tr("Size of the faces"))
                    .show(ui, |ui| settings.detail.size_fields(ui));
            } else {
                Block::new(id.with("falloff"), Icon::Curve, tr("Falloff")).show(ui, |ui| {
                    let own = settings.of_mut(&kind);
                    let has_falloff = !matches!(kind.mark, Some(Mark::Group));
                    if has_falloff && !matches!(kind.footprint, Footprint::Wide(_)) {
                        falloff_fields(ui, ctx.extensions, own);
                    }
                    border_fields(ui, &kind, own);
                });
            }
            if kind.reach != Reach::Start {
                let own = settings.of_mut(&kind);
                let summary = pen_summary(&kind, own);
                let block = Block::new(id.with("pen"), Icon::Pen, tr("Pressure of the pen"));
                block
                    .closed(&summary)
                    .show(ui, |ui| pen_fields(ui, &kind, own));
                let summary = trail_summary(&kind, own);
                let block = Block::new(id.with("stroke"), Icon::Smear, tr("Stroke"));
                block
                    .closed(&summary)
                    .show(ui, |ui| trail_fields(ui, &kind, own));
            }
            if kind.detail != DetailUse::Only && reads_texture(&kind) {
                let own = settings.of_mut(&kind);
                let summary = texture_panel::summary(&own.texture);
                let block = Block::new(id.with("texture"), Icon::Texture, tr("Brush texture"));
                block.closed(&summary).show(ui, |ui| {
                    texture_panel::fields(ui, &kind, &files, own);
                    if is_broken {
                        caption(ui, tr("The image cannot be read."));
                    }
                });
            }
            if !kind.own.is_empty() {
                Block::new(id.with("own"), Icon::Options, tr("Only this brush")).show(ui, |ui| {
                    own_fields(ui, &kind, settings.of_mut(&kind));
                });
            }
            if let Some(cloth) = kind.cloth {
                let title = tr("What the cloth is made of");
                Block::new(id.with("cloth"), Icon::Grid, title).show(ui, |ui| {
                    cloth_panel::fields(ui, &cloth.drive, &mut settings.of_mut(&kind).cloth)
                });
            }
            if kind.plane_use != PlaneUse::Nothing {
                let title = tr("Plane and normal");
                let block = Block::new(id.with("plane"), Icon::AlongNormals, title);
                block.closed("").show(ui, |ui| {
                    plane::fields(ui, &kind, &mut settings.of_mut(&kind).plane);
                });
            }
            let summary = symmetry_panel::summary(&settings.symmetry);
            let block = Block::new(id.with("symmetry"), Icon::Symmetry, tr("Symmetry"));
            block.closed(&summary).show(ui, |ui| {
                symmetry_panel::fields(ui, &mut settings.symmetry);
            });
            let summary = guards::summary(ctx.extensions, &settings.guards);
            let block = Block::new(id.with("guards"), Icon::Lock, tr("Automatic protection"));
            block.closed(&summary).show(ui, |ui| {
                guards::fields(ui, ctx.extensions, &mut settings.guards);
            });
        });
    }
}

/// The settings of a tool that works on a part of the view.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `tool` - The tool.
/// * `settings` - What the user chose.
fn area_fields(ui: &mut Ui, tool: &AreaTool, settings: &mut SculptSettings) {
    ScrollArea::vertical().show(ui, |ui| {
        let id = ui.scope_id().with(tool.id);
        Block::new(id, tool.icon, tr(tool.label)).show(ui, |ui| {
            caption(ui, tr(tool.help));
            settings.area.fields(ui, tool);
        });
        let sides = SculptSymmetry {
            locked: [false; 3],
            repeated: [false; 3],
            ..settings.symmetry
        };
        let summary = symmetry_panel::summary(&sides);
        let block = Block::new(id.with("symmetry"), Icon::Symmetry, tr("Symmetry"));
        block.closed(&summary).show(ui, |ui| {
            symmetry_panel::side_fields(ui, &mut settings.symmetry);
        });
    });
}

/// Says why nothing can be sculpted, with a button if one can help.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `ctx` - Where changes go.
/// * `missing` - The reason.
pub fn missing_field(ui: &mut Ui, ctx: &mut PanelContext, missing: Missing) {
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

/// How large and how strong the brush is.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `kind` - The brush.
/// * `settings` - What the user chose.
fn brush_fields(ui: &mut Ui, kind: &SculptBrushKind, settings: &mut SculptSettings) {
    let has_size = settings.of(kind).trail.method != Method::Anchored;
    if has_size {
        radius_field(ui, kind, settings);
    }
    let own = settings.of_mut(kind);
    if has_strength(kind) {
        number_field(ui, tr("Strength"), &mut own.strength, &level());
    }
    if let Some(ways) = kind.ways {
        let label = tr("Way");
        let current = usize::from(own.is_inverted);
        let field = |ui: &mut Ui| segments(ui, label, current, &ways.map(tr));
        if let Some(chosen) = Property::new(label).show(ui, field).0 {
            own.is_inverted = chosen == 1;
        }
    }
    if kind.mark.is_none() && kind.grip.is_none() && kind.detail != DetailUse::Only {
        number_field(ui, tr("Smoothing"), &mut own.smoothing, &level());
    }
    if has_size {
        measure_fields(ui, kind, settings);
    }
}

/// Whether a brush does more or less than it could.
///
/// # Arguments
///
/// * `kind` - The brush.
fn has_strength(kind: &SculptBrushKind) -> bool {
    !matches!(kind.mark, Some(Mark::Group)) && kind.detail != DetailUse::Only
}

/// How the brush gets weaker from its center, with a picture of it.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `extensions` - Has the shapes.
/// * `own` - What the user chose for the brush.
fn falloff_fields(ui: &mut Ui, extensions: &Extensions, own: &mut BrushSettings) {
    let Some(current) = own.falloff(extensions) else {
        return;
    };
    curve(ui, &current);
    let all = falloffs(extensions);
    let names: Vec<_> = all.iter().map(|shape| tr(shape.label)).collect();
    let label = tr("Curve");
    let field = |ui: &mut Ui| choice(ui, label, Some(tr(current.label)), &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        own.falloff = all[chosen].id.to_owned();
    }
}

/// What a brush paints with: the two colors, and how they go with what is below.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `extensions` - Has the ways to mix colors.
/// * `kind` - The brush.
/// * `settings` - What the user chose.
fn color_fields(
    ui: &mut Ui,
    extensions: &Extensions,
    kind: &SculptBrushKind,
    settings: &mut SculptSettings,
) {
    color_pair(ui, settings);
    let own = settings.of_mut(kind);
    let Some(current) = own.blend(extensions) else {
        return;
    };
    let all = color_modes(extensions);
    let names: Vec<_> = all.iter().map(|mode| tr(mode.label)).collect();
    let label = tr("Blending");
    let field = |ui: &mut Ui| choice(ui, label, Some(tr(current.label)), &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        own.blend = all[chosen].id.to_owned();
    }
}

/// The two colors that the user paints with.
///
/// # Arguments
///
/// * `ui` - What draws them.
/// * `settings` - Has them.
fn color_pair(ui: &mut Ui, settings: &mut SculptSettings) {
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

/// What is in the brush.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `kind` - The brush.
/// * `own` - What the user chose for it.
fn border_fields(ui: &mut Ui, kind: &SculptBrushKind, own: &mut BrushSettings) {
    if kind.footprint == Footprint::Ball && kind.grip.is_none() {
        let label = tr("Footprint");
        let names = ["Ball", "Circle"].map(tr);
        let current = usize::from(own.is_circle);
        let field = |ui: &mut Ui| segments(ui, label, current, &names);
        if let Some(chosen) = Property::new(label).show(ui, field).0 {
            own.is_circle = chosen == 1;
        }
    }
    if !matches!(kind.footprint, Footprint::Wide(_)) {
        number_field(ui, tr("Hardness"), &mut own.hardness, &level());
    }
    if kind.grip.is_none() {
        let label = tr("Front only");
        own.is_front_only ^= switch(ui, label, own.is_front_only);
    }
}

/// What the other brushes do not have.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `kind` - The brush.
/// * `own` - What the user chose for it.
fn own_fields(ui: &mut Ui, kind: &SculptBrushKind, own: &mut BrushSettings) {
    for (setting, value) in kind.own.iter().zip(&mut own.own) {
        if let OwnUnit::Choice(names) = setting.unit {
            own_choice(ui, setting, names, value);
            continue;
        }
        let [lowest, highest] = setting.limits.map(f64::from);
        let options = Number {
            range: lowest..=highest,
            has_gauge: setting.unit != OwnUnit::Length,
            decimals: if setting.unit == OwnUnit::Angle { 0 } else { 2 },
            speed: if setting.unit == OwnUnit::Angle {
                1.0
            } else {
                0.01
            },
            unit: match setting.unit {
                OwnUnit::Share | OwnUnit::Choice(_) => "",
                OwnUnit::Length => "m",
                OwnUnit::Angle => "°",
            },
            ..Number::default()
        };
        number_field(ui, tr(setting.label), value, &options);
    }
}

/// One of several names, for what only one brush has.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `setting` - What is chosen.
/// * `names` - The names.
/// * `value` - The number of the one that is chosen.
fn own_choice(ui: &mut Ui, setting: &OwnSetting, names: &[&'static str], value: &mut f32) {
    let label = tr(setting.label);
    let names: Vec<_> = names.iter().map(|name| tr(name)).collect();
    let current = names.get(*value as usize).copied();
    let field = |ui: &mut Ui| choice(ui, label, current, &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        *value = chosen as f32;
    }
}

/// Draws how the brush gets weaker, from its center on the left to its border.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `shape` - The shape.
fn curve(ui: &mut Ui, shape: &FalloffShape) {
    const POINTS: u32 = 40;
    let theme = Theme::of(ui);
    let size = vec2(ui.available_width(), 56.0);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(area, 8.0, theme.field);
    let inside = area.shrink(8.0);
    let points = (0..=POINTS).map(|point| point as f32 / POINTS as f32);
    let points = points.map(|distance| Pos2 {
        x: inside.left() + distance * inside.width(),
        y: inside.bottom() - (shape.falloff)(distance) * inside.height(),
    });
    let line = Stroke::new(1.5, theme.green_text);
    ui.painter().add(Shape::line(points.collect(), line));
    ui.add_space(4.0);
}

/// A number from 0 to 1.
pub fn level() -> Number {
    Number {
        range: 0.0..=1.0,
        has_gauge: true,
        ..Number::default()
    }
}

/// Something that is on or off. Returns whether the user clicked it.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `label` - Its name.
/// * `is_on` - Whether it is on.
pub fn switch(ui: &mut Ui, label: &str, is_on: bool) -> bool {
    let field = |ui: &mut Ui| check_row(ui, label, is_on);
    Property::new(label).show(ui, field).0
}

/// A number that the user can change.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `label` - Its name.
/// * `value` - The number.
/// * `options` - Its limits.
pub fn number_field(ui: &mut Ui, label: &str, value: &mut f32, options: &Number) {
    let field = |ui: &mut Ui| number(ui, label, f64::from(*value), options);
    if let Some(edited) = Property::new(label).show(ui, field).0 {
        *value = edited.value as f32;
    }
}
