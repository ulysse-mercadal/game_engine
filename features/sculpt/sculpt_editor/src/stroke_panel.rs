use crate::brush_panel::{level, number_field, switch};
use crate::settings::{BrushSettings, SculptSettings};
use crate::size::METERS;
use crate::trail::{Method, TrailSettings};
use editor_api::egui::Ui;
use editor_api::ui_kit::{Fold, Number, Property, SEPARATOR, choice, segments, tr};
use paint_editor_types::RADIUS;
use sculpt_editor_types::{DetailUse, SculptBrushKind};
use sculpt_types::{Footprint, PenUse, Reach};

/// What the user reads for each of them.
const METHODS: [(Method, &str); 6] = [
    (Method::Spaced, "Even spacing"),
    (Method::Dots, "Dots"),
    (Method::Dragged, "One dot to place"),
    (Method::Airbrush, "Airbrush"),
    (Method::Anchored, "Size with the mouse"),
    (Method::Line, "Straight line"),
];

/// How large the brush is.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `kind` - The brush.
/// * `settings` - What the user chose.
pub fn radius_field(ui: &mut Ui, kind: &SculptBrushKind, settings: &mut SculptSettings) {
    let on_screen = Number {
        range: f64::from(*RADIUS.start())..=f64::from(*RADIUS.end()),
        decimals: 0,
        speed: 1.0,
        unit: "px",
        ..Number::default()
    };
    let in_scene = Number {
        range: f64::from(*METERS.start())..=f64::from(*METERS.end()),
        decimals: 3,
        speed: 0.005,
        unit: "m",
        ..Number::default()
    };
    let size = settings.size_mut(kind);
    match size.is_in_scene {
        true => number_field(ui, tr("Radius"), &mut size.meters, &in_scene),
        false => number_field(ui, tr("Radius"), &mut size.points, &on_screen),
    }
}

/// What the radius is measured with, and whether it is the one of all the brushes.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `kind` - The brush.
/// * `settings` - What the user chose.
pub fn measure_fields(ui: &mut Ui, kind: &SculptBrushKind, settings: &mut SculptSettings) {
    let units = ["Pixels", "Scene"].map(tr);
    let current = usize::from(settings.size(kind).is_in_scene);
    let shared = settings.shares_size.then(|| tr("Shared"));
    let summary: Vec<_> = [Some(units[current]), shared]
        .into_iter()
        .flatten()
        .collect();
    let summary = summary.join(SEPARATOR);
    let title = tr("Measure of the radius");
    let fold = Fold::new(ui.scope_id().with("measure"), title);
    fold.closed(&summary).show(ui, |ui| {
        let label = tr("Measure in");
        let field = |ui: &mut Ui| segments(ui, label, current, &units);
        if let Some(chosen) = Property::new(label).show(ui, field).0 {
            settings.size_mut(kind).is_in_scene = chosen == 1;
        }
        settings.shares_size ^= switch(ui, tr("Shared"), settings.shares_size);
    });
}

/// What a pen changes when the user pushes it softly.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `kind` - The brush.
/// * `own` - What the user chose for it.
pub fn pen_fields(ui: &mut Ui, kind: &SculptBrushKind, own: &mut BrushSettings) {
    let is_spaced = has_pen_spacing(kind, &own.trail);
    let BrushSettings { pen, trail, .. } = own;
    for (label, value) in pen_values(kind, trail.method, pen) {
        *value ^= switch(ui, tr(label), *value);
    }
    if is_spaced {
        let spacing = &mut own.trail.is_pen_spacing;
        *spacing ^= switch(ui, tr("Spacing"), *spacing);
    }
}

/// What the block of the pen says while it is closed.
///
/// # Arguments
///
/// * `kind` - The brush.
/// * `own` - What the user chose for it.
pub fn pen_summary(kind: &SculptBrushKind, own: &BrushSettings) -> String {
    let mut pen = own.pen;
    let values = pen_values(kind, own.trail.method, &mut pen).into_iter();
    let used = values.filter_map(|(label, value)| value.then(|| tr(label)));
    let spacing = own.trail.is_pen_spacing && has_pen_spacing(kind, &own.trail);
    let used: Vec<_> = used.chain(spacing.then(|| tr("Spacing"))).collect();
    match used.is_empty() {
        true => tr("Nothing").to_owned(),
        false => used.join(SEPARATOR),
    }
}

/// Each thing that a pen can change for a brush, with its name.
///
/// # Arguments
///
/// * `kind` - The brush.
/// * `method` - How it follows the mouse.
/// * `pen` - What the user chose.
fn pen_values<'a>(
    kind: &SculptBrushKind,
    method: Method,
    pen: &'a mut PenUse,
) -> Vec<(&'static str, &'a mut bool)> {
    if kind.detail == DetailUse::Only {
        return vec![("Radius", &mut pen.radius)];
    }
    let mut values = vec![("Strength", &mut pen.strength)];
    if method != Method::Anchored {
        values.push(("Radius", &mut pen.radius));
    }
    if kind.mark.is_none() {
        values.push(("Smoothing", &mut pen.smoothing));
    }
    if !matches!(kind.footprint, Footprint::Wide(_)) {
        values.push(("Hardness", &mut pen.hardness));
    }
    values
}

/// Whether a pen can change how far from each other a brush touches the surface. A line is drawn once the pen is up.
///
/// # Arguments
///
/// * `kind` - The brush.
/// * `trail` - What the user chose for its way.
fn has_pen_spacing(kind: &SculptBrushKind, trail: &TrailSettings) -> bool {
    has_spacing(kind, trail) && trail.method != Method::Line
}

/// Whether the user chooses how far from each other a brush touches the surface.
///
/// # Arguments
///
/// * `kind` - The brush.
/// * `trail` - What the user chose for its way.
fn has_spacing(kind: &SculptBrushKind, trail: &TrailSettings) -> bool {
    kind.reach == Reach::Along || trail.method.is_spaced()
}

/// How the brush follows the mouse. A brush that takes the surface along has to follow it from place to place, so that
/// its method cannot change.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `kind` - The brush.
/// * `own` - What the user chose for it.
pub fn trail_fields(ui: &mut Ui, kind: &SculptBrushKind, own: &mut BrushSettings) {
    let has_method = kind.reach == Reach::Below;
    if has_method {
        let label = tr("Method");
        let has_single = !kind.needs_motion && kind.detail != DetailUse::Only;
        let methods = METHODS
            .iter()
            .filter(|(it, _)| has_single || !it.is_single());
        let methods: Vec<_> = methods.collect();
        let names: Vec<_> = methods.iter().map(|(_, name)| tr(name)).collect();
        let current = method_name(own.trail.method);
        let field = |ui: &mut Ui| choice(ui, label, Some(current), &names);
        if let Some(chosen) = Property::new(label).show(ui, field).0 {
            own.trail.method = methods[chosen].0;
        }
    }
    let method = own.trail.method;
    if has_spacing(kind, &own.trail) {
        let mut percent = own.spacing * 100.0;
        let spacing = Number {
            range: 1.0..=100.0,
            decimals: 0,
            speed: 0.5,
            unit: "%",
            ..Number::default()
        };
        number_field(ui, tr("Spacing"), &mut percent, &spacing);
        own.spacing = percent / 100.0;
    }
    if has_method && method == Method::Airbrush {
        let rate = Number {
            range: 0.01..=10.0,
            unit: "s",
            ..Number::default()
        };
        number_field(ui, tr("Every"), &mut own.trail.rate, &rate);
    }
    if has_method && !method.is_single() {
        number_field(ui, tr("Tremor"), &mut own.trail.jitter, &level());
    }
    if kind.can_build_up && !method.is_single() {
        own.builds_up ^= switch(ui, tr("Accumulate"), own.builds_up);
    }
    if !has_method || method.is_drawn() {
        steady_fields(ui, &mut own.trail);
    }
    if has_method && !method.is_single() {
        dash_fields(ui, &mut own.trail);
    }
}

/// What the block of the way says while it is closed.
///
/// # Arguments
///
/// * `kind` - The brush.
/// * `own` - What the user chose for it.
pub fn trail_summary(kind: &SculptBrushKind, own: &BrushSettings) -> String {
    match kind.reach {
        Reach::Below => method_name(own.trail.method).to_owned(),
        Reach::Along | Reach::Start => format!("{} %", (own.spacing * 100.0).round()),
    }
}

/// What the user reads for a method.
///
/// # Arguments
///
/// * `method` - The method.
fn method_name(method: Method) -> &'static str {
    let mut all = METHODS.iter();
    let found = all.find(|(other, _)| *other == method);
    found.map_or("", |(_, name)| tr(name))
}

/// How the brush stays behind the mouse.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `trail` - What the user chose.
fn steady_fields(ui: &mut Ui, trail: &mut TrailSettings) {
    let summary = tr(if trail.is_steady { "Yes" } else { "No" });
    let fold = Fold::new(ui.scope_id().with("steady"), tr("Stabilize"));
    fold.closed(summary).show(ui, |ui| {
        trail.is_steady ^= switch(ui, tr("Follow from behind"), trail.is_steady);
        if trail.is_steady {
            let delay = Number {
                range: 1.0..=200.0,
                decimals: 0,
                speed: 1.0,
                unit: "px",
                ..Number::default()
            };
            let resistance = Number {
                range: 0.0..=0.99,
                ..level()
            };
            number_field(ui, tr("Distance"), &mut trail.delay, &delay);
            number_field(ui, tr("Resistance"), &mut trail.resistance, &resistance);
        }
    });
}

/// How long the dashes of the stroke are.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `trail` - What the user chose.
fn dash_fields(ui: &mut Ui, trail: &mut TrailSettings) {
    let summary = tr(match trail.dash_share < 1.0 {
        true => "Dashes",
        false => "Continuous",
    });
    let fold = Fold::new(ui.scope_id().with("dashes"), tr("Dotted line"));
    fold.closed(summary).show(ui, |ui| {
        let length = Number {
            range: 1.0..=1000.0,
            decimals: 0,
            speed: 0.2,
            ..Number::default()
        };
        number_field(ui, tr("Full part"), &mut trail.dash_share, &level());
        let mut touches = trail.dash_length as f32;
        number_field(ui, tr("Length"), &mut touches, &length);
        trail.dash_length = touches.round() as u32;
    });
}
