//! What puts the selection on a shape, a point or a grid.

use crate::change::length;
use crate::elements::{for_each, what};
use editor_api::{FieldKind, FieldLook};
use modeling_editor_types::{Given, OperationEntry, OperationLook, menus};
use std::f32::consts::TAU;

/// How to show the operations that adjust and align.
pub fn looks() -> Vec<OperationLook> {
    vec![
        to_circle(),
        flatten(),
        space_loops(),
        relax_loops(),
        curve_loops(),
        follow_lines(),
        warp(),
        snap_to_grid(),
        snap_to(),
    ]
}

/// A line of the menu.
///
/// # Arguments
///
/// * `label` - What the user reads.
fn line(label: &'static str) -> OperationEntry {
    OperationEntry::new(label, &menus::ALIGN)
}

/// How far vertices go towards their new place.
fn strength() -> FieldLook {
    let strength = FieldLook::new("strength", "Strength").limits(0.0, 1.0);
    strength.decimals(2)
}

/// Whether a line turns little by little.
fn is_round() -> FieldLook {
    FieldLook::new("is_round", "Round line")
}

/// Whether vertices get the same distance.
fn is_even() -> FieldLook {
    FieldLook::new("is_even", "Evenly")
}

/// The axes of the view, that the user has no reason to write.
fn view() -> FieldLook {
    FieldLook::new("view", "Axes of the view").closed()
}

fn to_circle() -> OperationLook {
    OperationLook::new("mesh.to_circle")
        .field(length("radius", "Radius").at_least(0.0))
        .field(is_even())
        .field(FieldLook::new("is_flat", "On a plane"))
        .field(strength())
        .entry(line("To a circle"))
}

fn flatten() -> OperationLook {
    let directions = &[
        ("Closest", "The closest one"),
        ("Normal", "Along the faces"),
        ("View", "Facing the view"),
    ];
    OperationLook::new("mesh.flatten")
        .field(FieldLook::new("along", "Plane").variants(directions))
        .field(FieldLook::new("each_part", "Each part"))
        .field(strength())
        .field(view())
        .entry(line("Flatten").given("view", Given::View))
}

fn space_loops() -> OperationLook {
    OperationLook::new("mesh.space_loops")
        .field(is_round())
        .field(strength())
        .entry(OperationEntry::new(
            "Space the loops evenly",
            &menus::TRANSFORM,
        ))
}

fn relax_loops() -> OperationLook {
    OperationLook::new("mesh.relax_loops")
        .field(FieldLook::new("repeat", "Iterations").limits(1.0, 100.0))
        .field(is_round())
        .field(is_even())
        .entry(OperationEntry::new("Relax the loops", &menus::TRANSFORM))
}

fn curve_loops() -> OperationLook {
    OperationLook::new("mesh.curve_loops")
        .field(is_even())
        .field(strength())
        .entry(OperationEntry::new(
            "Curve between two loops",
            &menus::TRANSFORM,
        ))
}

/// The lines come from elsewhere, such as from notes.
fn follow_lines() -> OperationLook {
    let spreads = &[
        ("AsBefore", "The same shares as before"),
        ("Even", "The same distance"),
        ("Closest", "At the closest point"),
    ];
    OperationLook::new("mesh.follow_lines")
        .field(FieldLook::new("lines", "Lines").closed())
        .field(FieldLook::new("spread", "Between the vertices").variants(spreads))
        .field(strength())
        .entry(OperationEntry::hidden("Follow a line"))
}

fn warp() -> OperationLook {
    let angle = |name, label| {
        let angle = FieldLook::new(name, label).kind(FieldKind::Angle);
        angle.unit("°").decimals(1)
    };
    let entry = OperationEntry::new("Bend around the cursor", &menus::TRANSFORM).with("angle", TAU);
    let entry = entry.given("center", Given::Cursor);
    OperationLook::new("mesh.warp")
        .field(angle("angle", "Angle"))
        .field(angle("start", "Start"))
        .field(length("center", "Center"))
        .field(view())
        .entry(entry.given("view", Given::View))
}

fn snap_to_grid() -> OperationLook {
    let entry = line("Selection to the grid").given("step", Given::GridStep);
    OperationLook::new("mesh.snap_to_grid")
        .field(length("step", "Step").at_least(0.001))
        .field(FieldLook::new("object", "Place of the object").closed())
        .entry(entry.given("object", Given::Object))
}

fn snap_to() -> OperationLook {
    let targets = &[("Point", "At a point"), ("Active", "On the active one")];
    let to_cursor = |label| line(label).given("point", Given::Cursor);
    let together = to_cursor("Selection to the cursor, together");
    let look = OperationLook::new("mesh.snap_to")
        .field(FieldLook::new("to", "Place").variants(targets))
        .field(length("point", "Point"))
        .field(FieldLook::new("keeps_shape", "Keep the shape"))
        .field(what())
        .entry(to_cursor("Selection to the cursor"))
        .entry(together.with("keeps_shape", true));
    let to_active = line("Selection to the active one").with("to", "Active");
    for_each(look, &to_active)
}
