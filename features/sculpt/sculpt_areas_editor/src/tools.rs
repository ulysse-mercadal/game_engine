use crate::trim;
use editor_api::egui::Key;
use editor_api::ui_kit::Icon;
use sculpt_editor_types::{AreaShape, AreaTool};
use sculpt_types::{AreaInput, SculptEdit, new_group};

pub const NOTHING: &str = "Nothing is in this area";

/// What the plugin adds.
pub const ALL: [AreaTool; 5] = [
    AreaTool {
        id: "sculpt.area_mask",
        label: "Protect",
        help: "Protects an area from the brushes",
        icon: Icon::Mask,
        key: Some(Key::B),
        change: protect,
        ..TOOL
    },
    AreaTool {
        id: "sculpt.area_hide",
        label: "Hide",
        help: "Puts the faces of an area away",
        icon: Icon::Hidden,
        change: hide,
        ..TOOL
    },
    AreaTool {
        id: "sculpt.area_group",
        label: "Group faces",
        help: "Puts the faces of an area in a new group",
        icon: Icon::Group,
        change: group,
        ..TOOL
    },
    AreaTool {
        id: "sculpt.area_trim",
        label: "Cut",
        help: "Removes or adds the volume of an area",
        icon: Icon::Knife,
        is_volume: true,
        options: trim::OPTIONS,
        change: trim::trim,
        ..TOOL
    },
    AreaTool {
        id: "sculpt.area_flatten",
        label: "Flatten",
        help: "Lays on a line what is beside it",
        icon: Icon::Flatten,
        shapes: &[AreaShape::Line],
        has_opposite: false,
        change: flatten,
        ..TOOL
    },
];

/// What most of the tools have.
const TOOL: AreaTool = AreaTool {
    id: "",
    label: "",
    help: "",
    icon: Icon::Lasso,
    order: 0,
    shapes: &AreaShape::ALL,
    has_opposite: true,
    key: None,
    is_volume: false,
    options: &[],
    change: |_| Err(NOTHING),
};

/// Protects the vertices, or frees them.
///
/// # Arguments
///
/// * `input` - The sculpture and the area.
///
/// # Errors
///
/// Fails if no vertex is there.
fn protect(input: &AreaInput) -> Result<SculptEdit, &'static str> {
    let new = if input.is_opposite { 0.0 } else { 1.0 };
    let old = input.sculpture.mask.iter();
    let mask = old.zip(found(input.vertices())?);
    let mask = mask.map(|(old, is_in)| if is_in { new } else { *old });
    Ok(SculptEdit::Mask(mask.collect()))
}

/// Puts the faces away, or shows them again.
///
/// # Arguments
///
/// * `input` - The sculpture and the area.
///
/// # Errors
///
/// Fails if no face is there, or if none would be visible.
fn hide(input: &AreaInput) -> Result<SculptEdit, &'static str> {
    let old = input.sculpture.hidden.iter();
    let hidden = old.zip(found(input.faces())?);
    let hidden = hidden.map(|(old, is_in)| if is_in { !input.is_opposite } else { *old });
    let hidden: Vec<_> = hidden.collect();
    match hidden.contains(&false) {
        true => Ok(SculptEdit::Hidden(hidden)),
        false => Err("Nothing would be visible anymore"),
    }
}

/// Puts the visible faces in a new group, or takes them out of their groups.
///
/// # Arguments
///
/// * `input` - The sculpture and the area.
///
/// # Errors
///
/// Fails if no visible face is there.
fn group(input: &AreaInput) -> Result<SculptEdit, &'static str> {
    let (groups, hidden) = (input.sculpture.groups, input.sculpture.hidden);
    let new = if input.is_opposite {
        0
    } else {
        new_group(groups)
    };
    let faces = input.faces().into_iter().zip(hidden);
    let faces = found(
        faces
            .map(|(is_in, is_hidden)| is_in && !is_hidden)
            .collect(),
    )?;
    let groups = groups.iter().zip(faces);
    let groups = groups.map(|(old, is_in)| if is_in { new } else { *old });
    Ok(SculptEdit::Groups(groups.collect()))
}

/// Lays the vertices of the visible faces on the line, as far as they are free.
///
/// # Arguments
///
/// * `input` - The sculpture and the area.
///
/// # Errors
///
/// Fails if no vertex is there.
fn flatten(input: &AreaInput) -> Result<SculptEdit, &'static str> {
    let (mesh, topology) = (input.sculpture.mesh, input.sculpture.topology);
    let is_shown = |vertex: u32| {
        let mut faces = topology.vertex_faces(vertex);
        faces.any(|face| !input.sculpture.hidden[face as usize])
    };
    let vertices = (0..).zip(input.vertices());
    let vertices = vertices.map(|(vertex, is_in)| is_in && is_shown(vertex));
    let vertices = (0..).zip(found(vertices.collect())?);
    let places = vertices.map(|(vertex, is_in)| {
        let place = mesh.position(vertex);
        if !is_in {
            return place;
        }
        let laid = input.area.flatten(place, input.normal(vertex));
        laid.lerp(place, input.sculpture.mask[vertex as usize])
    });
    Ok(SculptEdit::Places(places.collect()))
}

/// The same elements, if one of them is in the area.
///
/// # Arguments
///
/// * `elements` - Whether each one is in the area.
///
/// # Errors
///
/// Fails if none of them is.
fn found(elements: Vec<bool>) -> Result<Vec<bool>, &'static str> {
    match elements.contains(&true) {
        true => Ok(elements),
        false => Err(NOTHING),
    }
}
