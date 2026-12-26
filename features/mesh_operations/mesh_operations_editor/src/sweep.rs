//! What extrudes several times.

use crate::change::{EXTRUDE, length};
use editor_api::{FieldKind, FieldLook};
use modeling_editor_types::{Given, MotionHandle, OperationEntry, OperationLook, menus};
use std::f32::consts::TAU;

/// How to show the operations that extrude the selection several times.
pub fn looks() -> Vec<OperationLook> {
    vec![extrude_repeat(), spin()]
}

/// How many times the selection is extruded.
fn steps() -> FieldLook {
    FieldLook::new("steps", "Steps").limits(1.0, 1000.0)
}

fn extrude_repeat() -> OperationLook {
    let entry = OperationEntry::new("Repeat the extrusion", &menus::EXTRUDE)
        .way_of(EXTRUDE)
        .handle(MotionHandle::Pull)
        .by_mouse(&["offset"]);
    OperationLook::new("mesh.extrude_repeat")
        .field(steps())
        .field(length("offset", "Distance"))
        .entry(entry.follows_mouse())
}

fn spin() -> OperationLook {
    let angle = FieldLook::new("angle", "Angle").kind(FieldKind::Angle);
    let entry = OperationEntry::new("Make a screw", &menus::EDGE_CUT);
    OperationLook::new("mesh.spin")
        .field(steps())
        .field(FieldLook::new("copies", "Copies"))
        .field(angle.unit("°").decimals(1))
        .field(FieldLook::new("axis", "Axis").decimals(3))
        .field(length("center", "Center"))
        .field(length("height", "Height of a turn"))
        .field(FieldLook::new("stretch", "Stretch of the object").closed())
        .entry({
            let entry = entry.with("angle", TAU).with("height", 1.0);
            entry.given("center", Given::Cursor)
        })
        .entry(OperationEntry::hidden("Spin").follows_mouse())
}
