use crate::settings::{BrushSettings, SculptSettings};
use crate::target::{Missing, Target};
use editor_api::egui::{Pos2, ScrollArea, Sense, Shape, Stroke, Ui, vec2};
use editor_api::ui_kit::{
    Block, Button, ButtonKind, Icon, Number, Property, Theme, axis_toggles, caption, choice,
    number, segments, tr,
};
use editor_api::{GameState, Panel, PanelContext};
use engine_api::Extensions;
use modeling_editor_types::MakeMeshEditable;
use paint_editor_types::{FalloffShape, RADIUS, falloffs};
use sculpt_editor_types::SculptBrushKind;
use sculpt_types::Reach;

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
        let settings = ctx.session.get_or_default::<SculptSettings>();
        let Some(kind) = settings.kind(ctx.extensions) else {
            return caption(ui, tr("No plugin has a brush."));
        };
        ScrollArea::vertical().show(ui, |ui| {
            let id = ui.scope_id();
            let title = tr(kind.label);
            Block::new(id.with("brush"), kind.icon, title).show(ui, |ui| {
                caption(ui, tr(kind.help));
                brush_fields(ui, &kind, settings);
            });
            Block::new(id.with("falloff"), Icon::Curve, tr("Falloff")).show(ui, |ui| {
                falloff_fields(ui, ctx.extensions, settings.of_mut(&kind));
            });
            Block::new(id.with("symmetry"), Icon::Symmetry, tr("Symmetry")).show(ui, |ui| {
                symmetry_field(ui, &mut settings.symmetry);
            });
        });
    }
}

/// Says why nothing can be sculpted, with a button if one can help.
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

/// How large and how strong the brush is.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `kind` - The brush.
/// * `settings` - What the user chose.
fn brush_fields(ui: &mut Ui, kind: &SculptBrushKind, settings: &mut SculptSettings) {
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
    let spacing = Number {
        range: 1.0..=100.0,
        decimals: 0,
        speed: 0.5,
        unit: "%",
        ..Number::default()
    };
    number_field(ui, tr("Radius"), &mut settings.radius, &size);
    let own = settings.of_mut(kind);
    number_field(ui, tr("Strength"), &mut own.strength, &level);
    if let Some(ways) = kind.ways {
        let label = tr("Way");
        let current = usize::from(own.is_inverted);
        let field = |ui: &mut Ui| segments(ui, label, current, &ways.map(tr));
        if let Some(chosen) = Property::new(label).show(ui, field).0 {
            own.is_inverted = chosen == 1;
        }
    }
    if kind.reach == Reach::Below {
        let mut percent = own.spacing * 100.0;
        number_field(ui, tr("Spacing"), &mut percent, &spacing);
        own.spacing = percent / 100.0;
    }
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

/// The axes that have two sides.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `symmetry` - Whether each one has.
fn symmetry_field(ui: &mut Ui, symmetry: &mut [bool; 3]) {
    let label = tr("Mirror");
    let field = |ui: &mut Ui| axis_toggles(ui, label, symmetry.map(Some));
    if let Some(axis) = Property::new(label).show(ui, field).0 {
        symmetry[axis] = !symmetry[axis];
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
