use crate::tools::NOTHING;
use edit_mesh_types::{Domain, EditMesh, LARGEST, names};
use glam::Affine3A;
use mesh_tools_types::keep_faces;
use mesh_volumes_types::{Volumes, combined};
use sculpt_editor_types::AreaOption;
use sculpt_types::{AreaForm, AreaInput, NoVolume, SculptEdit, new_group};

const OPEN: &str = "This mesh cannot be cut. It must not have any hole.";

/// What the user can choose, in the order of [`Choice`].
pub const OPTIONS: &[AreaOption] = &[
    AreaOption {
        label: "Effect",
        choices: &["Remove", "Add", "Join"],
        is_used: |_| true,
    },
    AreaOption {
        label: "Direction",
        choices: &["Into the view", "Surface"],
        is_used: |_| true,
    },
    AreaOption {
        label: "Sides",
        choices: &["As seen", "Straight"],
        is_used: |chosen| chosen[Choice::Direction as usize] == 0,
    },
    AreaOption {
        label: "Depth",
        choices: &["Whole", "Around"],
        is_used: |_| true,
    },
];

/// The place of each option in [`OPTIONS`].
enum Choice {
    Effect,
    Direction,
    Sides,
    Depth,
}

/// What the volume of the area does to the mesh.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Effect {
    Remove,
    Add,
    /// It is only put with the mesh, even where both overlap.
    Join,
}

/// Removes the volume of the area from the mesh, or adds it. The faces that this makes are in a new group.
///
/// # Arguments
///
/// * `input` - The sculpture and the area.
///
/// # Errors
///
/// Fails if this changes nothing or leaves nothing, if the user has to start on the surface, or if the volumes cannot be
/// combined.
pub fn trim(input: &AreaInput) -> Result<SculptEdit, &'static str> {
    let mesh = input.sculpture.mesh;
    let effect = Effect::of(input);
    let (mut volume, operation) = drawn(input, effect)?;
    if volume.count(Domain::Face) == 0 {
        return Err(NOTHING);
    }
    let group = new_group(input.sculpture.groups);
    let groups = volume.values_mut::<i32>(Domain::Face, names::GROUP);
    groups.fill(group);
    let new = put(mesh, &volume, operation)?;
    let count = new.count(Domain::Face);
    if count == 0 {
        return Err("Nothing would be left");
    }
    let groups = new.values::<i32>(Domain::Face, names::GROUP);
    let is_cut = groups.is_some_and(|groups| groups.contains(&group));
    if !is_cut && count == mesh.count(Domain::Face) {
        return Err(NOTHING);
    }
    let alone = keep_faces(mesh, |_| false);
    let new = match (effect, alone.count(Domain::Vertex)) {
        (Effect::Join, _) | (_, 0) => new,
        _ => new.joined(&alone, Affine3A::IDENTITY),
    };
    Ok(SculptEdit::Mesh(Box::new(new)))
}

impl Effect {
    /// What the user wants.
    ///
    /// # Arguments
    ///
    /// * `input` - What they chose.
    fn of(input: &AreaInput) -> Self {
        match (input.option(Choice::Effect as usize), input.is_opposite) {
            (0, true) | (1, false) => Self::Add,
            (2, false) => Self::Join,
            _ => Self::Remove,
        }
    }
}

/// The volume to put with the mesh, on every side of the symmetry, and how.
///
/// # Arguments
///
/// * `input` - The sculpture and the area.
/// * `effect` - What the volume is for.
///
/// # Errors
///
/// Fails if there is no such volume.
fn drawn(input: &AreaInput, effect: Effect) -> Result<(EditMesh, Option<Volumes>), &'static str> {
    let option = |choice: Choice| input.option(choice as usize);
    let form = AreaForm {
        start: input.start,
        is_on_surface: option(Choice::Direction) == 1,
        is_straight: option(Choice::Sides) == 1,
        is_short: option(Choice::Depth) == 1,
        is_everywhere: false,
    };
    if form.start.is_none() && (form.is_on_surface || form.is_short) {
        return Err("Start to draw on the surface");
    }
    let within = (effect != Effect::Join).then_some(Volumes::Union);
    let all = |form: AreaForm| {
        let volumes = input.area.volumes(input.sculpture.mesh, &form);
        let volumes = volumes.map_err(|reason| match reason {
            NoVolume::Empty => NOTHING,
            NoVolume::FromItsSide => "This surface is seen from its side",
        });
        let mut volumes = volumes?.into_iter();
        let first = volumes.next().ok_or(NOTHING)?;
        volumes.try_fold(first, |all, volume| put(&all, &volume, within))
    };
    let inside = all(form)?;
    match (effect, input.area.is_inverted()) {
        (Effect::Join, false) => Ok((inside, None)),
        (Effect::Add, false) => Ok((inside, Some(Volumes::Union))),
        (Effect::Remove, false) => Ok((inside, Some(Volumes::Difference))),
        (Effect::Remove, true) if form.is_short => {
            let around = all(AreaForm {
                is_everywhere: true,
                ..form
            })?;
            let outside = put(&around, &inside, Some(Volumes::Difference))?;
            Ok((outside, Some(Volumes::Difference)))
        }
        (Effect::Remove, true) => Ok((inside, Some(Volumes::Intersection))),
        (_, true) => Err("Only the inside of an outline can be added"),
    }
}

/// Puts two meshes together.
///
/// # Arguments
///
/// * `mesh` - The first one.
/// * `other` - The second one, at the same place.
/// * `operation` - What to keep of their volumes. `None` for all their faces.
///
/// # Errors
///
/// Fails if one of them is not closed, or if they are too large.
fn put(
    mesh: &EditMesh,
    other: &EditMesh,
    operation: Option<Volumes>,
) -> Result<EditMesh, &'static str> {
    if mesh.count(Domain::Corner) + other.count(Domain::Corner) > LARGEST {
        return Err("This mesh is too large");
    }
    let both = mesh.joined(other, Affine3A::IDENTITY);
    let Some(operation) = operation else {
        return Ok(both);
    };
    combined(&both, mesh.count(Domain::Face) as u32, operation).map_err(|_| OPEN)
}
