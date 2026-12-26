use editor_api::FieldLook;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Fold, Number, Property, SEPARATOR, axis_toggles, number, tr, vector};
use sculpt_types::SculptSymmetry;

/// The smallest and the largest distance between two times that the same is done, in meters.
const DISTANCES: [f64; 2] = [0.001, 1000.0];

const AXES: [&str; 3] = ["X", "Y", "Z"];

/// The limits of the numbers of a symmetry.
pub fn look() -> FieldLook {
    let most = f64::from(SculptSymmetry::MOST_COPIES);
    FieldLook::new("symmetry", "Symmetry")
        .field(FieldLook::new("copies", "Copies").limits(1.0, most))
        .field(FieldLook::new("distance", "Distance").limits(DISTANCES[0], DISTANCES[1]))
}

/// Lets the user choose where else the brush does the same, and which way it can move the surface.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `symmetry` - What the user chose.
pub fn fields(ui: &mut Ui, symmetry: &mut SculptSymmetry) {
    axes(ui, tr("Mirror"), &mut symmetry.mirror);
    motion_fields(ui, symmetry);
    around_fields(ui, symmetry);
}

/// The same, for what does not move along the surface: only the other sides and the copies around an axis count.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `symmetry` - What the user chose.
pub fn side_fields(ui: &mut Ui, symmetry: &mut SculptSymmetry) {
    axes(ui, tr("Mirror"), &mut symmetry.mirror);
    around_fields(ui, symmetry);
}

/// Which way the surface moves, and how far the same is done again.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `symmetry` - What the user chose.
fn motion_fields(ui: &mut Ui, symmetry: &mut SculptSymmetry) {
    axes(ui, tr("Lock"), &mut symmetry.locked);
    axes(ui, tr("Repeat"), &mut symmetry.repeated);
    let distance = Number {
        range: DISTANCES[0]..=DISTANCES[1],
        speed: 0.01,
        unit: "m",
        ..Number::default()
    };
    for (axis, name) in AXES.into_iter().enumerate() {
        if symmetry.repeated[axis] {
            let label = format!("{} {name}", tr("Distance"));
            let value = f64::from(symmetry.distance[axis]);
            let field = |ui: &mut Ui| number(ui, &label, value, &distance);
            if let Some(edited) = Property::new(&label).show(ui, field).0 {
                symmetry.distance[axis] = edited.value as f32;
            }
        }
    }
}

/// How many times the same is done around each axis.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `symmetry` - What the user chose.
fn around_fields(ui: &mut Ui, symmetry: &mut SculptSymmetry) {
    let summary = symmetry.copies.map(|it| it.to_string()).join(SEPARATOR);
    let fold = Fold::new(ui.scope_id().with("around"), tr("Around an axis"));
    fold.closed(&summary).show(ui, |ui| {
        let copies = Number {
            range: 1.0..=f64::from(SculptSymmetry::MOST_COPIES),
            decimals: 0,
            speed: 0.1,
            ..Number::default()
        };
        let label = tr("Copies");
        let values = symmetry.copies.map(|it| Some(f64::from(it)));
        let field = |ui: &mut Ui| vector(ui, label, &values, &copies);
        if let Some((axis, edited)) = Property::new(label).show(ui, field).0 {
            symmetry.copies[axis] = edited.value.round() as u32;
        }
    });
}

/// What the block of the symmetry says while it is closed.
///
/// # Arguments
///
/// * `symmetry` - What the user chose.
pub fn summary(symmetry: &SculptSymmetry) -> String {
    let named = |axes: [bool; 3]| {
        let names = AXES.into_iter().zip(axes);
        names.filter_map(|(name, is_on)| is_on.then_some(name))
    };
    let after = |label: &str, axes: [bool; 3]| {
        let names: Vec<_> = named(axes).collect();
        (!names.is_empty()).then(|| format!("{label} {}", names.join(" ")))
    };
    let mirrored = named(symmetry.mirror).map(str::to_owned);
    let others = [
        after(tr("Lock"), symmetry.locked),
        after(tr("Repeat"), symmetry.repeated),
    ];
    let copies = AXES.into_iter().zip(symmetry.copies);
    let copies = copies.filter(|(_, count)| *count > 1);
    let copies = copies.map(|(name, count)| format!("{count} × {name}"));
    let all = mirrored.chain(others.into_iter().flatten()).chain(copies);
    all.collect::<Vec<_>>().join(SEPARATOR)
}

/// Axes that are on or off.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `label` - What they are for.
/// * `axes` - Whether each one is on.
pub fn axes(ui: &mut Ui, label: &str, axes: &mut [bool; 3]) {
    let field = |ui: &mut Ui| axis_toggles(ui, label, axes.map(Some));
    if let Some(axis) = Property::new(label).show(ui, field).0 {
        axes[axis] = !axes[axis];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_block_tells_all_that_is_on() {
        let symmetry = SculptSymmetry {
            mirror: [true, false, false],
            locked: [false, true, true],
            copies: [1, 5, 1],
            ..SculptSymmetry::NONE
        };
        let expected = ["X", "Lock Y Z", "5 × Y"].join(SEPARATOR);
        assert_eq!(summary(&symmetry), expected);
        assert_eq!(summary(&SculptSymmetry::NONE), "");
    }
}
