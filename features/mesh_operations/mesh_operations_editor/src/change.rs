//! What moves, cuts and adds.

use crate::lessons;
use edit_mesh_types::Domain;
use editor_api::egui::{Key, Modifiers};
use editor_api::ui_kit::{Icon, KeyPart};
use editor_api::{FieldKind, FieldLook};
use modeling_editor_types::{
    Carried, Given, MeshToolLook, MotionHandle, OperationEntry, OperationLook, Switch, Target,
    fade_field, families, menus, sections,
};

/// The setting that changes what is around the selection.
pub const SPREAD: &str = "spread";

/// The setting that changes the other side of the mesh.
pub const SYMMETRY: &str = "symmetry";

/// The setting that merges what is moved with what is there.
pub const MERGE_CLOSER_THAN: &str = "merge_closer_than";

/// The tool that extrudes. The other ways to do it are choices in its panel.
pub const EXTRUDE: &str = "mesh_operations.extrude";

/// The tool that bevels, which edges and vertices share.
const BEVEL: &str = "mesh_operations.bevel";

const NO_OVERLAP: Switch = Switch::new(&[KeyPart::Key(Key::C)], "clamps", "Avoid overlaps");

const BEVEL_KEYS: &[Switch] = &[
    Switch::new(&[KeyPart::Key(Key::M)], "measured", "Measures otherwise"),
    NO_OVERLAP,
];

const LOOP_KEYS: &[Switch] = &[
    Switch::new(&[KeyPart::Key(Key::E)], "is_even", "Follow the loop beside"),
    Switch::new(&[KeyPart::Key(Key::F)], "flips", "On the other side"),
];

const PUSH_KEYS: &[Switch] = &[Switch::new(&[KeyPart::Key(Key::E)], "is_even", "Evenly")];

const INSET_KEYS: &[Switch] = &[
    Switch::new(&[KeyPart::Key(Key::I)], "each_face", "Each face alone"),
    Switch::new(&[KeyPart::Key(Key::O)], "goes_out", "Around the selection"),
    Switch::new(
        &[KeyPart::Key(Key::B)],
        "follows_borders",
        "Along open borders",
    ),
];

/// The tool that smooths, with two ways to do it.
const SMOOTH: &str = "mesh_operations.smooth";

/// How to show the operations that change the shape of a mesh.
pub fn looks() -> Vec<OperationLook> {
    let transforms = [move_selected(), rotate(), resize()];
    let transforms = transforms.map(|look| {
        let look = with_spread(look).field(auto_merge());
        look.keep(MERGE_CLOSER_THAN)
    });
    let mut looks = Vec::from(transforms);
    looks.extend([
        push(),
        extrude(),
        duplicate(),
        OperationLook::new("mesh.split").entry(mesh("Split").key(Key::Y)),
        smooth(),
        smooth_in_place(),
        merge(),
        merge_close(),
        fill(),
        bevel_vertices(),
        loop_cut(),
        bevel_edges(),
        subdivide(),
        bridge(),
        inset(),
        extrude_faces(),
        OperationLook::new("mesh.triangulate")
            .entry(face("Convert to triangles").shortcut(Modifiers::COMMAND, Key::T)),
    ]);
    looks.extend(extrude_parts());
    looks
}

/// An entry of the menu of the whole mesh.
///
/// # Arguments
///
/// * `label` - What the user reads.
fn mesh(label: &'static str) -> OperationEntry {
    OperationEntry::new(label, &menus::MESH)
}

/// An entry of the menu of the edges.
///
/// # Arguments
///
/// * `label` - What the user reads.
fn edge(label: &'static str) -> OperationEntry {
    OperationEntry::new(label, &menus::EDGE)
}

/// An entry of the menu of the faces.
///
/// # Arguments
///
/// * `label` - What the user reads.
fn face(label: &'static str) -> OperationEntry {
    OperationEntry::new(label, &menus::FACE)
}

/// A length, in meters.
///
/// # Arguments
///
/// * `name` - The name of the setting.
/// * `label` - What the user reads.
pub fn length(name: &'static str, label: &'static str) -> FieldLook {
    FieldLook::new(name, label).unit("m").decimals(3)
}

fn auto_merge() -> FieldLook {
    let distance = length(MERGE_CLOSER_THAN, "Merge closer than").limits(0.0, 1.0);
    distance.decimals(4)
}

/// Adds the settings that change what is around the selection, and on the other side.
///
/// # Arguments
///
/// * `look` - The operation.
pub fn with_spread(look: OperationLook) -> OperationLook {
    let spread = FieldLook::new(SPREAD, "Around the selection")
        .field(length("radius", "Radius").at_least(0.0))
        .field(FieldLook::new("follows_edges", "Along the edges"))
        .field(fade_field())
        .closed();
    with_symmetry(look.field(spread).keep(SPREAD))
}

/// Adds the setting that changes the other side of the mesh.
///
/// # Arguments
///
/// * `look` - The operation.
fn with_symmetry(look: OperationLook) -> OperationLook {
    let symmetry = FieldLook::new(SYMMETRY, "Symmetry")
        .field(FieldLook::new("x", "X"))
        .field(FieldLook::new("y", "Y"))
        .field(FieldLook::new("z", "Z"))
        .field(FieldLook::new("stays_on_side", "Do not go across"))
        .closed();
    look.field(symmetry).keep(SYMMETRY)
}

fn move_selected() -> OperationLook {
    let entry = OperationEntry::hidden("Move").icon(Icon::Move).key(Key::G);
    OperationLook::new("mesh.move")
        .field(length("offset", "Distance"))
        .entry(
            entry
                .carries(Carried::Selection)
                .again(&["mesh.slide_edges", "mesh.slide_vertices"]),
        )
}

fn rotate() -> OperationLook {
    let angle = FieldLook::new("angle", "Angle").kind(FieldKind::Angle);
    let entry = OperationEntry::hidden("Rotate")
        .icon(Icon::Rotate)
        .key(Key::R);
    OperationLook::new("mesh.rotate")
        .field(angle.unit("°").decimals(1))
        .field(FieldLook::new("axis", "Axis").decimals(3))
        .field(length("center", "Center"))
        .field(FieldLook::new("is_each_alone", "Each on its own"))
        .field(FieldLook::new("stretch", "Stretch of the object").closed())
        .entry(entry.follows_mouse())
}

fn resize() -> OperationLook {
    let entry = OperationEntry::hidden("Resize")
        .icon(Icon::Scale)
        .key(Key::S);
    OperationLook::new("mesh.resize")
        .field(FieldLook::new("factors", "Factors").decimals(3))
        .field(length("center", "Center"))
        .field(FieldLook::new("is_each_alone", "Each on its own"))
        .entry(entry.follows_mouse())
}

fn push() -> OperationLook {
    let tool = MeshToolLook::new(
        "mesh_operations.push",
        "Along normals",
        Icon::AlongNormals,
        &sections::DEFORM,
        50,
    )
    .in_family(&families::VOLUME)
    .taught_by(lessons::PUSH);
    let entry = OperationEntry::hidden("Push along the normals")
        .shortcut(Modifiers::ALT, Key::S)
        .held_as(tool)
        .handle(MotionHandle::Stem)
        .switched_by(PUSH_KEYS)
        .by_mouse(&["distance"]);
    let look = OperationLook::new("mesh.push_along_normals")
        .field(length("distance", "Distance"))
        .field(FieldLook::new("is_even", "Evenly"));
    with_symmetry(look).entry(entry.follows_mouse())
}

fn extrude() -> OperationLook {
    let tool = MeshToolLook::new(EXTRUDE, "Extrude", Icon::Extrude, &sections::BUILD, 10)
        .in_family(&families::EXTRUDE)
        .taught_by(lessons::EXTRUDE);
    let entry = OperationEntry::hidden("Extrude")
        .key(Key::E)
        .held_as(tool)
        .handle(MotionHandle::Stem)
        .by_mouse(&["offset"]);
    OperationLook::new("mesh.extrude")
        .field(length("offset", "Distance"))
        .field(FieldLook::new("keeps_faces", "Keep the original faces"))
        .entry(entry.carries(Carried::Copy))
        .entry(
            OperationEntry::new("Extrude and keep the original faces", &menus::EXTRUDE)
                .with("keeps_faces", true)
                .only_for(Domain::Face)
                .carries(Carried::Copy),
        )
}

/// The edges of the selection without its faces, and its vertices without its edges.
fn extrude_parts() -> [OperationLook; 2] {
    [
        ("mesh.extrude_edges", "Extrude the edges only"),
        ("mesh.extrude_vertices", "Extrude the vertices only"),
    ]
    .map(|(operation, label)| {
        let entry = OperationEntry::new(label, &menus::EXTRUDE)
            .way_of(EXTRUDE)
            .handle(MotionHandle::Stem)
            .by_mouse(&["offset"]);
        OperationLook::new(operation)
            .field(length("offset", "Distance"))
            .entry(entry.carries(Carried::Copy))
    })
}

fn duplicate() -> OperationLook {
    let entry = mesh("Duplicate").icon(Icon::Duplicate);
    OperationLook::new("mesh.duplicate")
        .field(length("offset", "Distance"))
        .entry(
            entry
                .shortcut(Modifiers::SHIFT, Key::D)
                .carries(Carried::Copy),
        )
}

/// Adds the axes that vertices can move along.
///
/// # Arguments
///
/// * `look` - The operation.
fn with_axes(look: OperationLook) -> OperationLook {
    let axes = [("x", "X"), ("y", "Y"), ("z", "Z")];
    let axes = axes.map(|(name, label)| FieldLook::new(name, label));
    let look = axes.into_iter().fold(look, OperationLook::field);
    look.group("Axes", &["x", "y", "z"])
}

fn smooth() -> OperationLook {
    let strength = FieldLook::new("factor", "Strength").limits(0.0, 1.0);
    let tool = MeshToolLook::new(SMOOTH, "Smooth out", Icon::Smooth, &sections::DEFORM, 10)
        .in_family(&families::SURFACE)
        .taught_by(lessons::SMOOTH);
    let held = OperationEntry::hidden("Smooth the vertices")
        .held_as(tool)
        .handle(MotionHandle::Size)
        .by_mouse(&["factor"]);
    with_axes(OperationLook::new("mesh.smooth"))
        .field(strength.decimals(2))
        .field(FieldLook::new("repeat", "Iterations").limits(1.0, 1000.0))
        .entry(held.follows_mouse())
}

fn smooth_in_place() -> OperationLook {
    let strength = FieldLook::new("factor", "Strength").limits(0.0, 1.0);
    let entry = OperationEntry::new("Smooth without shrinking", &menus::VERTEX)
        .way_of(SMOOTH)
        .handle(MotionHandle::Size)
        .by_mouse(&["factor"])
        .follows_mouse();
    with_axes(OperationLook::new("mesh.smooth_in_place"))
        .field(strength.decimals(2))
        .field(FieldLook::new("repeat", "Iterations").limits(1.0, 1000.0))
        .entry(entry)
}

fn merge() -> OperationLook {
    let entry = |label| OperationEntry::new(label, &menus::MERGE);
    let places = &[
        ("Center", "At the center"),
        ("EachPart", "Each part"),
        ("First", "At the first one"),
        ("Last", "At the last one"),
        ("Point", "At a point"),
    ];
    let at_cursor = entry("At the cursor").with("place", "Point");
    let at_cursor = at_cursor.given("point", Given::Cursor);
    OperationLook::new("mesh.merge")
        .field(FieldLook::new("place", "Place").variants(places))
        .field(length("point", "Point"))
        .entry(entry("At the center"))
        .entry(entry("At the first one").with("place", "First"))
        .entry(entry("At the last one").with("place", "Last"))
        .entry(at_cursor)
        .entry(entry("Each part").with("place", "EachPart"))
}

fn merge_close() -> OperationLook {
    let distance = length("distance", "Merge closer than").at_least(0.0);
    OperationLook::new("mesh.merge_close")
        .field(distance.decimals(4))
        .entry(OperationEntry::new("Close ones", &menus::MERGE))
}

fn fill() -> OperationLook {
    OperationLook::new("mesh.fill")
        .entry(OperationEntry::new("New edge or face", &menus::VERTEX).key(Key::F))
}

/// Adds the settings that every bevel has.
///
/// # Arguments
///
/// * `look` - The operation.
fn bevel_fields(look: OperationLook) -> OperationLook {
    look.field(length("width", "Width").at_least(0.0))
        .field(FieldLook::new("segments", "Segments").limits(1.0, 100.0))
        .field(
            FieldLook::new("profile", "Roundness")
                .limits(0.0, 1.0)
                .decimals(2),
        )
        .field(FieldLook::new("clamps", "Avoid overlaps"))
        .group("Precision", &["clamps"])
}

fn bevel_vertices() -> OperationLook {
    let keys = Modifiers::COMMAND.plus(Modifiers::SHIFT);
    let entry = OperationEntry::new("Bevel vertices", &menus::VERTEX)
        .shortcut(keys, Key::B)
        .way_of(BEVEL)
        .handle(MotionHandle::Size)
        .by_mouse(&["width"]);
    bevel_fields(OperationLook::new("mesh.bevel_vertices"))
        .entry(entry.switched_by(&[NO_OVERLAP]).follows_mouse())
}

fn bevel_edges() -> OperationLook {
    let tool = MeshToolLook::new(BEVEL, "Chamfer", Icon::Bevel, &sections::BUILD, 30)
        .in_family(&families::BEVEL)
        .taught_by(lessons::BEVEL);
    let entry = edge("Bevel edges")
        .shortcut(Modifiers::COMMAND, Key::B)
        .held_as(tool)
        .handle(MotionHandle::Size)
        .by_mouse(&["width"]);
    let measured = FieldLook::new("measured", "Measured width").variants(&[
        ("Offset", "On each side"),
        ("Width", "Across the cut"),
        ("Depth", "As a depth"),
    ]);
    bevel_fields(OperationLook::new("mesh.bevel_edges"))
        .field(measured)
        .entry(entry.switched_by(BEVEL_KEYS).follows_mouse())
}

fn loop_cut() -> OperationLook {
    let tool = MeshToolLook::new(
        "mesh_operations.loop_cut",
        "Loop",
        Icon::LoopCut,
        &sections::CUT,
        10,
    )
    .in_family(&families::LOOP)
    .taught_by(lessons::LOOP_CUT);
    let entry = edge("Loop cut")
        .shortcut(Modifiers::COMMAND, Key::R)
        .held_as(tool)
        .handle(MotionHandle::AlongEdge)
        .by_mouse(&["slide"]);
    let smoothness = FieldLook::new("smoothness", "Smoothness").limits(0.0, 1.0);
    OperationLook::new("mesh.loop_cut")
        .field(FieldLook::new("edge", "Edge"))
        .field(FieldLook::new("cuts", "Cuts").limits(1.0, 500.0))
        .field(
            FieldLook::new("slide", "Slide")
                .limits(-1.0, 1.0)
                .decimals(3),
        )
        .field(FieldLook::new("is_even", "Follow the loop beside"))
        .field(FieldLook::new("flips", "On the other side"))
        .field(smoothness.decimals(3))
        .entry(
            entry
                .switched_by(LOOP_KEYS)
                .target(Target::Edge("edge"))
                .follows_mouse(),
        )
}

fn subdivide() -> OperationLook {
    let smoothness = FieldLook::new("smoothness", "Smoothness").limits(0.0, 1.0);
    let along_normals = FieldLook::new("along_normals", "Along normals").limits(0.0, 1.0);
    OperationLook::new("mesh.subdivide")
        .field(FieldLook::new("cuts", "Cuts").limits(1.0, 500.0))
        .field(smoothness.decimals(3))
        .field(FieldLook::new("noise", "Noise").at_least(0.0).decimals(3))
        .field(along_normals.decimals(2))
        .field(FieldLook::new("seed", "Seed"))
        .entry(edge("Subdivide"))
}

fn bridge() -> OperationLook {
    let smoothness = FieldLook::new("smoothness", "Smoothness").limits(0.0, 1.0);
    let place = FieldLook::new("merges_at", "Merge at").limits(0.0, 1.0);
    OperationLook::new("mesh.bridge")
        .field(FieldLook::new("cuts", "Cuts").limits(0.0, 500.0))
        .field(smoothness.decimals(3))
        .field(FieldLook::new("twist", "Twist"))
        .field(FieldLook::new("merges", "Merge both lines"))
        .field(place.decimals(2))
        .entry(edge("Bridge"))
}

fn inset() -> OperationLook {
    let tool = MeshToolLook::new(
        "mesh_operations.inset",
        "Inset",
        Icon::Inset,
        &sections::BUILD,
        20,
    )
    .taught_by(lessons::INSET);
    let entry = face("Inset")
        .key(Key::I)
        .held_as(tool)
        .handle(MotionHandle::Size)
        .by_mouse(&["thickness"]);
    OperationLook::new("mesh.inset")
        .field(length("thickness", "Thickness").at_least(0.0))
        .field(length("depth", "Depth"))
        .field(FieldLook::new("each_face", "Each face alone"))
        .field(FieldLook::new("goes_out", "Around the selection"))
        .field(FieldLook::new("follows_borders", "Along open borders"))
        .field(FieldLook::new("is_even", "Evenly"))
        .entry(entry.switched_by(INSET_KEYS).follows_mouse())
}

fn extrude_faces() -> OperationLook {
    let entry = OperationEntry::new("Extrude each face", &menus::EXTRUDE)
        .way_of(EXTRUDE)
        .handle(MotionHandle::Stem)
        .by_mouse(&["distance"]);
    OperationLook::new("mesh.extrude_faces")
        .field(length("distance", "Distance"))
        .entry(entry.only_for(Domain::Face).follows_mouse())
}
