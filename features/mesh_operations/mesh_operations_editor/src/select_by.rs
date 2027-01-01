//! What to work on, found by what it is.

use crate::elements::{COMPARE, for_each, what};
use crate::select::{adds, angle};
use edit_mesh_types::Domain;
use editor_api::FieldLook;
use modeling_editor_types::{OperationEntry, OperationLook, menus};

/// How to show the operations that look for elements of a kind.
pub fn looks() -> Vec<OperationLook> {
    let sides = OperationLook::new("mesh.select_by_sides")
        .field(compare())
        .field(FieldLook::new("sides", "Sides").at_least(3.0))
        .field(adds());
    let edges = OperationLook::new("mesh.select_by_edges")
        .field(compare())
        .field(FieldLook::new("edges", "Edges").at_least(0.0))
        .field(FieldLook::new("only_inside", "Only inside of the surface"))
        .field(adds());
    let mut looks = similar();
    looks.extend([
        OperationLook::new("mesh.select_similar_regions").entry(entry("Similar regions")),
        OperationLook::new("mesh.select_sharp")
            .field(angle())
            .field(adds())
            .entry(entry("Sharp edges").leaves(Domain::Edge)),
        non_manifold(),
        for_each(
            OperationLook::new("mesh.select_loose")
                .field(what())
                .field(adds()),
            &entry("Loose elements"),
        ),
        OperationLook::new("mesh.select_interior")
            .field(adds())
            .entry(entry("Faces inside")),
        sides
            .entry(entry("Faces by number of sides"))
            .entry(counted(
                "Faces with more than 4 sides",
                "More",
                ("sides", 4),
            ))
            .entry(counted("Triangles", "Equal", ("sides", 3))),
        edges
            .entry(entry("Vertices by number of edges").leaves(Domain::Vertex))
            .entry(counted("Poles", "Different", ("edges", 4)).leaves(Domain::Vertex)),
        OperationLook::new("mesh.select_ungrouped")
            .field(adds())
            .entry(entry("Vertices without a group").leaves(Domain::Vertex)),
        OperationLook::new("mesh.select_by_attribute")
            .field(FieldLook::new("name", "Name"))
            .field(FieldLook::new("from", "At least").decimals(2))
            .field(adds())
            .entry(entry("By attribute").leaves(Domain::Face)),
    ]);
    looks
}

/// An entry of the menu of what is found by its kind.
///
/// # Arguments
///
/// * `label` - What the user reads.
fn entry(label: &'static str) -> OperationEntry {
    OperationEntry::new(label, &menus::SELECT_BY)
}

/// An entry that looks for a number.
///
/// # Arguments
///
/// * `label` - What the user reads.
/// * `compare` - How the number must be.
/// * `wanted` - The setting that has the number, with it.
fn counted(
    label: &'static str,
    compare: &'static str,
    wanted: (&'static str, u32),
) -> OperationEntry {
    let (name, number) = wanted;
    entry(label).with("compare", compare).with(name, number)
}

/// How a number must be.
fn compare() -> FieldLook {
    FieldLook::new("compare", "Comparison").variants(COMPARE)
}

fn non_manifold() -> OperationLook {
    let entry = entry("Incorrect geometry");
    OperationLook::new("mesh.select_non_manifold")
        .field(what())
        .field(FieldLook::new("wires", "Edges without a face"))
        .field(FieldLook::new("borders", "Edges of the holes"))
        .field(FieldLook::new("shared", "Edges with too many faces"))
        .field(FieldLook::new("turned", "Faces turned over"))
        .field(FieldLook::new("vertices", "Vertices"))
        .field(adds())
        .entry(entry.clone().only_for(Domain::Vertex))
        .entry(entry.clone().with("what", "Edges").only_for(Domain::Edge))
        .entry(
            entry
                .with("what", "Edges")
                .only_for(Domain::Face)
                .leaves(Domain::Edge),
        )
}

/// The traits that vertices can have in common.
const OF_VERTICES: &[(&str, &str)] = &[
    ("Direction", "Direction"),
    ("Faces", "Number of faces"),
    ("Edges", "Number of edges"),
    ("Groups", "Groups"),
];

/// The traits that edges can have in common.
const OF_EDGES: &[(&str, &str)] = &[
    ("Length", "Length"),
    ("Direction", "Direction of the edge"),
    ("Faces", "Number of faces"),
    ("Angle", "Angle between the faces"),
    ("Crease", "Crease"),
    ("Bevel", "Bevel weight"),
    ("Seam", "Seam"),
    ("Sharp", "Sharp edge"),
];

/// The traits that faces can have in common.
const OF_FACES: &[(&str, &str)] = &[
    ("Material", "Material"),
    ("Area", "Area"),
    ("Sides", "Number of sides"),
    ("Perimeter", "Perimeter"),
    ("Direction", "Direction"),
    ("Plane", "Same plane"),
    ("Smooth", "Smooth shading"),
];

/// A line of the menu for each trait that the selected elements can have in common.
fn similar() -> Vec<OperationLook> {
    let kinds = [
        ("mesh.select_similar_vertices", Domain::Vertex, OF_VERTICES),
        ("mesh.select_similar_edges", Domain::Edge, OF_EDGES),
        ("mesh.select_similar_faces", Domain::Face, OF_FACES),
    ];
    let looks = kinds.into_iter().map(|(operation, selects, traits)| {
        let look = OperationLook::new(operation)
            .field(FieldLook::new("by", "Trait").variants(traits))
            .field(compare())
            .field(
                FieldLook::new("reach", "Tolerance")
                    .at_least(0.0)
                    .decimals(3),
            )
            .field(angle());
        let entries = traits.iter().map(|(name, label)| {
            let entry = OperationEntry::new(label, &menus::SIMILAR);
            entry.with("by", *name).only_for(selects)
        });
        entries.fold(look, OperationLook::entry)
    });
    looks.collect()
}
