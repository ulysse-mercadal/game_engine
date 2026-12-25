//! What moves, cuts and adds.

use edit_mesh_types::Domain;
use editor_api::egui::{Key, Modifiers};
use editor_api::ui_kit::Icon;
use editor_api::{FieldKind, FieldLook};
use modeling_editor_types::{Given, OperationEntry, OperationLook, Target, menus};

/// The setting that changes what is around the selection.
pub const SPREAD: &str = "spread";

/// The setting that merges what is moved with what is there.
pub const MERGE_CLOSER_THAN: &str = "merge_closer_than";

/// How to show the operations that change the shape of a mesh.
pub fn looks() -> Vec<OperationLook> {
    let transforms = [move_selected(), rotate(), resize()];
    let transforms = transforms.map(|look| {
        let look = look.field(spread()).keep(SPREAD);
        look.field(auto_merge()).keep(MERGE_CLOSER_THAN)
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
            .entry(face("Triangulate").shortcut(Modifiers::COMMAND, Key::T)),
        OperationLook::new("mesh.flip").entry(face("Flip")),
        make_consistent(),
    ]);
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

fn spread() -> FieldLook {
    FieldLook::new(SPREAD, "Around the selection")
        .field(length("radius", "Radius").at_least(0.0))
        .field(FieldLook::new("follows_edges", "Along the edges"))
}

fn move_selected() -> OperationLook {
    let entry = mesh("Move").icon(Icon::Move).key(Key::G);
    OperationLook::new("mesh.move")
        .field(length("offset", "Distance"))
        .entry(entry.follows_mouse())
}

fn rotate() -> OperationLook {
    let angle = FieldLook::new("angle", "Angle").kind(FieldKind::Angle);
    let entry = mesh("Rotate").icon(Icon::Rotate).key(Key::R);
    OperationLook::new("mesh.rotate")
        .field(angle.unit("°").decimals(1))
        .field(FieldLook::new("axis", "Axis").decimals(3))
        .field(length("center", "Center"))
        .field(FieldLook::new("stretch", "Stretch of the object").closed())
        .entry(entry.follows_mouse())
}

fn resize() -> OperationLook {
    let entry = mesh("Resize").icon(Icon::Scale).key(Key::S);
    OperationLook::new("mesh.resize")
        .field(FieldLook::new("factors", "Factors").decimals(3))
        .field(length("center", "Center"))
        .entry(entry.follows_mouse())
}

fn push() -> OperationLook {
    let entry = mesh("Push along the normals").shortcut(Modifiers::ALT, Key::S);
    OperationLook::new("mesh.push_along_normals")
        .field(length("distance", "Distance"))
        .entry(entry.follows_mouse())
}

fn extrude() -> OperationLook {
    OperationLook::new("mesh.extrude")
        .field(length("offset", "Distance"))
        .entry(mesh("Extrude").key(Key::E).follows_mouse())
}

fn duplicate() -> OperationLook {
    let entry = mesh("Duplicate").icon(Icon::Duplicate);
    OperationLook::new("mesh.duplicate")
        .field(length("offset", "Distance"))
        .entry(entry.shortcut(Modifiers::SHIFT, Key::D).follows_mouse())
}

fn smooth() -> OperationLook {
    let strength = FieldLook::new("factor", "Strength").limits(0.0, 1.0);
    OperationLook::new("mesh.smooth")
        .field(strength.decimals(2))
        .field(FieldLook::new("repeat", "Iterations").limits(1.0, 1000.0))
        .entry(OperationEntry::new("Smooth the vertices", &menus::VERTEX))
}

fn smooth_in_place() -> OperationLook {
    let strength = FieldLook::new("factor", "Strength").limits(0.0, 1.0);
    let entry = OperationEntry::new("Smooth without shrinking", &menus::VERTEX);
    OperationLook::new("mesh.smooth_in_place")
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
        .entry(OperationEntry::new("Collapse the edges", &menus::DELETE).with("place", "EachPart"))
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
        .entry(face("Fill"))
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
    let entry = OperationEntry::new("Bevel vertices", &menus::VERTEX).shortcut(keys, Key::B);
    bevel_fields(OperationLook::new("mesh.bevel_vertices")).entry(entry.follows_mouse())
}

fn bevel_edges() -> OperationLook {
    let entry = edge("Bevel edges").shortcut(Modifiers::COMMAND, Key::B);
    bevel_fields(OperationLook::new("mesh.bevel_edges")).entry(entry.follows_mouse())
}

fn loop_cut() -> OperationLook {
    let entry = edge("Loop cut").shortcut(Modifiers::COMMAND, Key::R);
    OperationLook::new("mesh.loop_cut")
        .field(FieldLook::new("edge", "Edge"))
        .field(FieldLook::new("cuts", "Cuts").limits(1.0, 500.0))
        .field(
            FieldLook::new("slide", "Slide")
                .limits(-1.0, 1.0)
                .decimals(3),
        )
        .entry(entry.target(Target::Edge("edge")).follows_mouse())
}

fn subdivide() -> OperationLook {
    OperationLook::new("mesh.subdivide")
        .field(FieldLook::new("cuts", "Cuts").limits(1.0, 500.0))
        .entry(edge("Subdivide"))
}

fn bridge() -> OperationLook {
    OperationLook::new("mesh.bridge")
        .field(FieldLook::new("twist", "Twist"))
        .entry(edge("Bridge"))
}

fn inset() -> OperationLook {
    let entry = face("Inset").key(Key::I);
    OperationLook::new("mesh.inset")
        .field(length("thickness", "Thickness").at_least(0.0))
        .field(length("depth", "Depth"))
        .field(FieldLook::new("each_face", "Each face alone"))
        .entry(entry.follows_mouse())
}

fn extrude_faces() -> OperationLook {
    let entry = face("Extrude each face").shortcut(Modifiers::ALT, Key::E);
    OperationLook::new("mesh.extrude_faces")
        .field(length("distance", "Distance"))
        .entry(entry.only_for(Domain::Face).follows_mouse())
}

fn make_consistent() -> OperationLook {
    let inside = Modifiers::COMMAND.plus(Modifiers::SHIFT);
    OperationLook::new("mesh.make_consistent")
        .field(FieldLook::new("inside", "Towards the inside"))
        .entry(face("Turn outside").shortcut(Modifiers::SHIFT, Key::N))
        .entry(
            face("Turn inside")
                .shortcut(inside, Key::N)
                .with("inside", true),
        )
}
