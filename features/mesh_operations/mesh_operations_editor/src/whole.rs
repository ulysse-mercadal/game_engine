//! What works on both sides of a shape, or on its order and its values.

use crate::change::length;
use crate::elements::{for_each, what};
use edit_mesh_types::Domain;
use editor_api::{FieldKind, FieldLook};
use modeling_editor_types::{Given, OperationEntry, OperationLook, menus};

/// How to show these operations.
pub fn looks() -> Vec<OperationLook> {
    vec![
        convex_hull(),
        symmetrize(),
        remesh_voxels(),
        remesh_quads(),
        even_detail(),
        snap_to_symmetry(),
        mirror(),
        set_attribute(),
        sort(),
    ]
}

/// The axis that goes through a mirror.
fn axis() -> FieldLook {
    FieldLook::new("axis", "Axis").variants(&[("X", "X"), ("Y", "Y"), ("Z", "Z")])
}

fn convex_hull() -> OperationLook {
    OperationLook::new("mesh.convex_hull")
        .field(FieldLook::new("removes_inside", "Remove what is inside"))
        .field(FieldLook::new("joins_flat", "Join the flat faces"))
        .entry(OperationEntry::new("Convex hull", &menus::MESH))
}

fn symmetrize() -> OperationLook {
    let sides = &[("Below", "Below 0"), ("Above", "Above 0")];
    OperationLook::new("mesh.symmetrize")
        .field(axis())
        .field(FieldLook::new("keeps", "Side to copy").variants(sides))
        .field(length("merge_closer_than", "Merge closer than").at_least(0.0))
        .entry(OperationEntry::new("Make symmetric", &menus::MIRROR))
}

fn remesh_voxels() -> OperationLook {
    let angle = FieldLook::new("flattens", "Merge flat faces").kind(FieldKind::Angle);
    let angle = angle.limits(0.0, 90.0).unit("°").decimals(1);
    OperationLook::new("mesh.remesh_voxels")
        .field(length("size", "Size").at_least(0.001))
        .field(angle.starts_at(1.0).absent("Never"))
        .field(FieldLook::new("keeps_volume", "Keep the volume"))
        .entry(OperationEntry::hidden("Remesh with voxels"))
}

fn remesh_quads() -> OperationLook {
    let angle = FieldLook::new("sharp", "Sharp edges").kind(FieldKind::Angle);
    let angle = angle.limits(0.0, 180.0).unit("°").decimals(0);
    OperationLook::new("mesh.remesh_quads")
        .field(FieldLook::new("count", "Number of faces").at_least(1.0))
        .field(angle.starts_at(45.0).absent("Rounded"))
        .field(FieldLook::new("x", "Mirror X"))
        .field(FieldLook::new("y", "Mirror Y"))
        .field(FieldLook::new("z", "Mirror Z"))
        .field(FieldLook::new("is_smooth", "Smooth shading"))
        .field(FieldLook::new("seed", "Seed"))
        .entry(OperationEntry::hidden("Remesh with quads"))
}

fn even_detail() -> OperationLook {
    OperationLook::new("mesh.even_detail")
        .field(length("longest", "Longest edge").at_least(0.001))
        .field(FieldLook::new("cuts", "Cut"))
        .field(FieldLook::new("merges", "Merge"))
        .entry(OperationEntry::new("Same detail everywhere", &menus::MESH))
}

fn snap_to_symmetry() -> OperationLook {
    let sides = &[
        ("Middle", "Both move"),
        ("Below", "Below 0"),
        ("Above", "Above 0"),
    ];
    OperationLook::new("mesh.snap_to_symmetry")
        .field(axis())
        .field(FieldLook::new("follows", "Side that stays").variants(sides))
        .field(length("closer_than", "Closer than").at_least(0.0))
        .entry(OperationEntry::new("Repair the symmetry", &menus::MIRROR))
}

fn mirror() -> OperationLook {
    let places = &[
        ("Selection", "Middle of the selection"),
        ("Origin", "Origin of the object"),
    ];
    let look = OperationLook::new("mesh.mirror")
        .field(axis())
        .field(FieldLook::new("place", "Place").variants(places));
    let axes = [("Along X", "X"), ("Along Y", "Y"), ("Along Z", "Z")];
    let lines =
        axes.map(|(label, axis)| OperationEntry::new(label, &menus::MIRROR).with("axis", axis));
    lines.into_iter().fold(look, OperationLook::entry)
}

fn set_attribute() -> OperationLook {
    let kinds = &[
        ("Mark", "Mark"),
        ("Whole", "Whole number"),
        ("Number", "Number"),
        ("Vector", "Three numbers"),
    ];
    let look = OperationLook::new("mesh.set_attribute")
        .field(what())
        .field(FieldLook::new("name", "Name"))
        .field(FieldLook::new("value", "Value").variants(kinds));
    for_each(look, &OperationEntry::new("Set an attribute", &menus::MESH))
}

fn sort() -> OperationLook {
    let orders = &[
        ("Depth", "From near to far"),
        ("Sideways", "From left to right"),
        ("Distance", "From the cursor"),
        ("Material", "By material"),
        ("Selected", "Selected first"),
        ("Random", "At random"),
        ("Reversed", "Reverse the order"),
    ];
    let look = OperationLook::new("mesh.sort")
        .field(what())
        .field(FieldLook::new("by", "Order").variants(orders))
        .field(FieldLook::new("view", "Axes of the view").closed())
        .field(length("point", "Point"))
        .field(FieldLook::new("seed", "Seed"));
    orders.iter().fold(look, |look, (order, label)| {
        let line = OperationEntry::new(label, &menus::SORT).with("by", *order);
        let line = line.given("view", Given::View);
        let line = line.given("point", Given::Cursor);
        match *order {
            "Material" => look.entry(line.with("what", "Faces").only_for(Domain::Face)),
            _ => for_each(look, &line),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The start is in degrees, as the user sees it.
    #[test]
    fn angles_start_with_a_useful_value() {
        let start = |look: OperationLook, name: &str| {
            let mut fields = look.settings.fields.into_iter();
            fields.find(|field| field.name == name).unwrap().start
        };
        assert_eq!(start(remesh_quads(), "sharp"), Some(45.0));
        assert_eq!(start(remesh_voxels(), "flattens"), Some(1.0));
    }
}
