//! What slides, leans, rounds and extrudes in other ways.

use crate::change::{EXTRUDE, length, with_spread};
use crate::faces::angle;
use crate::lessons;
use edit_mesh_types::Domain;
use editor_api::FieldLook;
use editor_api::egui::{Key, Modifiers, PointerButton};
use editor_api::ui_kit::{Icon, KeyPart};
use modeling_editor_types::{
    Carried, Given, MeshToolLook, MotionHandle, OperationEntry, OperationLook, Switch, families,
    menus, sections,
};

/// How to show these operations.
pub fn looks() -> Vec<OperationLook> {
    vec![
        slide_edges(),
        slide_vertices(),
        offset_loops(),
        extrude_manifold(),
        extrude_along_normals(),
        extrude_to(),
        to_sphere(),
        shear(),
        push_pull(),
        randomize(),
    ]
}

/// A line of the menu that deforms, which follows the mouse.
///
/// # Arguments
///
/// * `label` - What the user reads.
fn deform(label: &'static str) -> OperationEntry {
    OperationEntry::new(label, &menus::DEFORM).follows_mouse()
}

/// A part of something, from 0 to 1.
///
/// # Arguments
///
/// * `name` - The name of the setting.
/// * `label` - What the user reads.
fn part(name: &'static str, label: &'static str) -> FieldLook {
    FieldLook::new(name, label).limits(0.0, 1.0).decimals(2)
}

/// The point to work around.
fn center() -> FieldLook {
    length("center", "Center")
}

const EDGE_KEYS: &[Switch] = &[
    Switch::new(&[KeyPart::Key(Key::E)], "is_even", "Evenly"),
    Switch::new(
        &[KeyPart::Key(Key::F)],
        "is_flipped",
        "Follow the other side",
    ),
];

const VERTEX_KEYS: &[Switch] = &[Switch::new(
    &[KeyPart::Key(Key::C)],
    "stays_on_edge",
    "Stop at the ends",
)];

fn slide_edges() -> OperationLook {
    let slide = FieldLook::new("slide", "Slide").limits(-1.0, 1.0);
    let tool = MeshToolLook::new(
        "mesh_operations.slide_edges",
        "Slide edges",
        Icon::SlideEdge,
        &sections::DEFORM,
        30,
    )
    .in_family(&families::SLIDE)
    .taught_by(lessons::SLIDE_EDGES);
    let entry = OperationEntry::new("Slide the edges", &menus::EDGE)
        .held_as(tool)
        .handle(MotionHandle::Closest)
        .switched_by(EDGE_KEYS)
        .by_mouse(&["slide"]);
    OperationLook::new("mesh.slide_edges")
        .field(slide.decimals(3))
        .field(FieldLook::new("is_even", "Evenly"))
        .field(FieldLook::new("is_flipped", "Follow the other side"))
        .entry(entry.follows_mouse())
}

fn slide_vertices() -> OperationLook {
    let entry = OperationEntry::new("Slide the vertices", &menus::VERTEX);
    let tool = MeshToolLook::new(
        "mesh_operations.slide_vertices",
        "Slide vertices",
        Icon::SlideVertex,
        &sections::DEFORM,
        40,
    )
    .in_family(&families::SLIDE)
    .taught_by(lessons::SLIDE_VERTICES);
    let entry = entry
        .shortcut(Modifiers::SHIFT, Key::V)
        .held_as(tool)
        .handle(MotionHandle::Closest)
        .switched_by(VERTEX_KEYS)
        .by_mouse(&["slide", "direction"]);
    OperationLook::new("mesh.slide_vertices")
        .field(FieldLook::new("slide", "Slide").decimals(3))
        .field(FieldLook::new("direction", "Direction").decimals(3))
        .field(FieldLook::new("stays_on_edge", "Stop at the ends"))
        .entry(entry.follows_mouse())
}

fn offset_loops() -> OperationLook {
    let tool = MeshToolLook::new(
        "mesh_operations.offset_loops",
        "Border",
        Icon::Border,
        &sections::CUT,
        20,
    )
    .in_family(&families::LOOP)
    .taught_by(lessons::OFFSET_LOOPS);
    let entry = OperationEntry::new("Cut on both sides", &menus::EDGE_CUT)
        .held_as(tool)
        .handle(MotionHandle::Middle)
        .by_mouse(&["slide"]);
    OperationLook::new("mesh.offset_loops")
        .field(part("slide", "Slide").decimals(3))
        .field(FieldLook::new("goes_around", "Go around the ends"))
        .entry(entry.leaves(Domain::Edge).follows_mouse())
}

fn extrude_manifold() -> OperationLook {
    let entry = OperationEntry::new("Extrude without extra edges", &menus::EXTRUDE)
        .way_of(EXTRUDE)
        .handle(MotionHandle::Pull)
        .by_mouse(&["offset"]);
    OperationLook::new("mesh.extrude_manifold")
        .field(length("offset", "Distance"))
        .entry(entry.only_for(Domain::Face).carries(Carried::Selection))
}

fn extrude_along_normals() -> OperationLook {
    let entry = OperationEntry::new("Extrude along the normals", &menus::EXTRUDE)
        .way_of(EXTRUDE)
        .handle(MotionHandle::Out)
        .by_mouse(&["distance"]);
    OperationLook::new("mesh.extrude_along_normals")
        .field(length("distance", "Distance"))
        .field(FieldLook::new("is_even", "Evenly"))
        .entry(entry.only_for(Domain::Face).follows_mouse())
}

fn extrude_to() -> OperationLook {
    let entry = OperationEntry::new("Extrude to the cursor", &menus::EXTRUDE);
    let to_mouse = OperationEntry::hidden("Extrude to the mouse");
    let to_mouse = to_mouse.clicked_with(PointerButton::Secondary, Modifiers::COMMAND);
    OperationLook::new("mesh.extrude_to")
        .field(length("point", "Point"))
        .field(FieldLook::new("turns", "Turn the faces"))
        .entry(entry.given("point", Given::Cursor))
        .entry(to_mouse.given("point", Given::Pointer))
}

fn to_sphere() -> OperationLook {
    let keys = Modifiers::SHIFT.plus(Modifiers::ALT);
    let look = OperationLook::new("mesh.to_sphere")
        .field(part("strength", "Strength"))
        .field(center());
    let tool = MeshToolLook::new(
        "mesh_operations.to_sphere",
        "To sphere",
        Icon::ToSphere,
        &sections::DEFORM,
        80,
    )
    .in_family(&families::FORM)
    .taught_by(lessons::TO_SPHERE);
    let entry = deform("To a sphere").shortcut(keys, Key::S);
    with_spread(look).entry(
        entry
            .held_as(tool)
            .handle(MotionHandle::Size)
            .by_mouse(&["strength", "center"]),
    )
}

fn shear() -> OperationLook {
    let keys = Modifiers::SHIFT
        .plus(Modifiers::ALT)
        .plus(Modifiers::COMMAND);
    let look = OperationLook::new("mesh.shear")
        .field(angle("angle", "Angle").limits(-88.0, 88.0))
        .field(FieldLook::new("is_vertical", "Vertical"))
        .field(center())
        .field(FieldLook::new("view", "Axes of the view").closed());
    let tool = MeshToolLook::new(
        "mesh_operations.shear",
        "Shear",
        Icon::Shear,
        &sections::DEFORM,
        70,
    )
    .in_family(&families::FORM)
    .taught_by(lessons::SHEAR);
    let entry = deform("Shear")
        .given("view", Given::View)
        .held_as(tool)
        .handle(MotionHandle::Middle)
        .by_mouse(&["angle", "center"]);
    with_spread(look).entry(entry.shortcut(keys, Key::S))
}

fn push_pull() -> OperationLook {
    let look = OperationLook::new("mesh.push_pull")
        .field(length("distance", "Distance"))
        .field(center());
    let tool = MeshToolLook::new(
        "mesh_operations.push_pull",
        "Push or pull",
        Icon::PushPull,
        &sections::DEFORM,
        60,
    )
    .in_family(&families::VOLUME)
    .taught_by(lessons::PUSH_PULL);
    with_spread(look).entry(
        deform("Push or pull")
            .held_as(tool)
            .handle(MotionHandle::Size)
            .by_mouse(&["distance", "center"]),
    )
}

fn randomize() -> OperationLook {
    let tool = MeshToolLook::new(
        "mesh_operations.randomize",
        "Randomize",
        Icon::Randomize,
        &sections::DEFORM,
        20,
    )
    .in_family(&families::SURFACE)
    .taught_by(lessons::RANDOMIZE);
    OperationLook::new("mesh.randomize")
        .field(length("distance", "Distance"))
        .field(part("evenness", "Evenness"))
        .field(part("along_normals", "Along the normals"))
        .field(FieldLook::new("seed", "Seed"))
        .entry(
            deform("Randomize")
                .held_as(tool)
                .handle(MotionHandle::Size)
                .by_mouse(&["distance"]),
        )
}
