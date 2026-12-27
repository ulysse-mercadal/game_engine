use crate::fair::{Keeps, fair};
use crate::shared::pointed;
use edit_mesh_types::{AttributeValue, Domain, names};
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::Icon;
use mesh_tools_types::{groups, in_parallel};
use sculpt_editor_types::{CommandChange, CommandKind, CommandMenu, SculptCommand};
use sculpt_types::{SculptEdit, SculptInput, new_group};
use std::collections::{BTreeMap, HashSet};

pub const MENU: CommandMenu = CommandMenu {
    id: "sculpt.groups",
    label: "Face groups",
    icon: Icon::Group,
    order: 20,
};

/// The most that two neighbors turn away from each other to look the same way, as a cosine: 20 degrees.
const SAME_WAY: f32 = 0.939_7;

/// How much an edge must be marked to separate two groups.
const MARKED: f32 = 0.5;

/// The commands of the groups of faces.
pub const ALL: [SculptCommand; 16] = [
    whole("sculpt.group_mask", "From the mask", |input| {
        let is_taken = |face| input.face_mask(face) > 0.5;
        take(input, is_taken).ok_or("No face is protected")
    }),
    whole("sculpt.group_visible", "From what is visible", |input| {
        take(input, |_| true).ok_or("No face is visible")
    }),
    whole("sculpt.group_selected", "From the selection", |input| {
        let selected = input.mesh.values::<bool>(Domain::Face, names::SELECTED);
        let is_taken = |face: u32| selected.is_some_and(|all| all[face as usize]);
        take(input, is_taken).ok_or("No face is selected")
    }),
    adjust("sculpt.group_grow", "Grow", |input| {
        let group = in_group(input)?;
        let is_near = |face| {
            input
                .faces_around(face)
                .any(|it| input.groups[it as usize] == group)
        };
        let old = |face: u32| input.groups[face as usize];
        Ok(each(
            input,
            |face| {
                if is_near(face) { group } else { old(face) }
            },
        ))
    })
    .with(KeyboardShortcut::new(Modifiers::COMMAND, Key::W)),
    adjust("sculpt.group_shrink", "Shrink", |input| {
        let group = in_group(input)?;
        Ok(each(input, |face| match input.groups[face as usize] {
            own if own == group => {
                let around = input.faces_around(face).map(|it| input.groups[it as usize]);
                around.filter(|it| *it != group).max().unwrap_or(group)
            }
            own => own,
        }))
    })
    .with(KeyboardShortcut::new(
        Modifiers::COMMAND.plus(Modifiers::ALT),
        Key::W,
    )),
    adjust("sculpt.group_fair", "Make fair", |input| {
        fair(input, in_group(input)?, Keeps::Places)
    }),
    adjust(
        "sculpt.group_fair_slopes",
        "Make fair up to the slopes",
        |input| fair(input, in_group(input)?, Keeps::Slopes),
    ),
    split("sculpt.group_parts", "By separate parts", |input| {
        Ok(between(input, |_| true))
    }),
    split(
        "sculpt.group_borders",
        "By the borders of the groups",
        |input| {
            let group = |face: u32| input.groups[face as usize];
            Ok(between(input, |[_, a, b]| group(a) == group(b)))
        },
    ),
    split("sculpt.group_materials", "By material", |input| {
        let material = |face| input.mesh.face_material(face);
        Ok(number(input, |face| material(face) as u32))
    }),
    split("sculpt.group_normals", "By where they look", |input| {
        let normals = in_parallel(input.groups.len(), |face| {
            input.mesh.face_normal(face as u32)
        });
        let normal = |face: u32| normals[face as usize];
        let is_same = |[_, a, b]: [u32; 3]| normal(a).dot(normal(b)) > SAME_WAY;
        Ok(between(input, is_same))
    }),
    split("sculpt.group_seams", "By seams", |input| {
        up_to(input, names::SEAM, |is_seam: bool| is_seam)
    }),
    split("sculpt.group_creases", "By creases", |input| {
        up_to(input, names::CREASE, |crease: f32| crease >= MARKED)
    }),
    split("sculpt.group_bevels", "By bevel weight", |input| {
        up_to(input, names::BEVEL_WEIGHT, |weight: f32| weight >= MARKED)
    }),
    split("sculpt.group_sharp", "By sharp edges", |input| {
        up_to(input, names::SHARP, |is_sharp: bool| is_sharp)
    }),
    SculptCommand::new(
        "sculpt.group_colors",
        "Change the colors",
        MENU,
        CommandKind::Chance,
        other_numbers,
    ),
];

/// A command that puts faces in one new group.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `change` - What it does.
const fn whole(id: &'static str, label: &'static str, change: CommandChange) -> SculptCommand {
    SculptCommand::new(id, label, MENU, CommandKind::Whole, change)
}

/// A command that changes the group that the user points at.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `change` - What it does.
const fn adjust(id: &'static str, label: &'static str, change: CommandChange) -> SculptCommand {
    SculptCommand::new(id, label, MENU, CommandKind::Adjust, change)
}

/// A command that puts all the faces in new groups.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `change` - What it does.
const fn split(id: &'static str, label: &'static str, change: CommandChange) -> SculptCommand {
    SculptCommand::new(id, label, MENU, CommandKind::New, change)
}

/// The group that the user points at.
///
/// # Arguments
///
/// * `input` - The mesh, with its groups.
///
/// # Errors
///
/// Fails if they do not point at a face, or if it is in no group.
fn in_group(input: &SculptInput) -> Result<i32, &'static str> {
    match pointed(input)? {
        0 => Err("This face is in no group"),
        group => Ok(group),
    }
}

/// The groups, one face after the other. The faces that are put away keep theirs.
///
/// # Arguments
///
/// * `input` - The mesh.
/// * `group` - Gives the one of a face.
fn each(input: &SculptInput, group: impl Fn(u32) -> i32 + Sync) -> SculptEdit {
    let groups = in_parallel(input.groups.len(), |face| match input.hidden[face] {
        true => input.groups[face],
        false => group(face as u32),
    });
    SculptEdit::Groups(groups)
}

/// Puts some of the visible faces in a new group. `None` if there are none.
///
/// # Arguments
///
/// * `input` - The mesh, with its groups.
/// * `is_taken` - Whether a face goes there.
fn take(input: &SculptInput, is_taken: impl Fn(u32) -> bool + Sync) -> Option<SculptEdit> {
    let mut visible = (0..)
        .zip(input.hidden)
        .filter(|(_, is_hidden)| !**is_hidden);
    visible.find(|(face, _)| is_taken(*face))?;
    let new = new_group(input.groups);
    let old = |face: u32| input.groups[face as usize];
    Some(each(
        input,
        |face| {
            if is_taken(face) { new } else { old(face) }
        },
    ))
}

/// Gives new groups to the visible faces, that have any number. They are not those of the faces that are put away.
///
/// # Arguments
///
/// * `input` - The mesh.
/// * `number` - The number of a face. Those with the same one are together.
fn number(input: &SculptInput, number: impl Fn(u32) -> u32) -> SculptEdit {
    let put_away = input.groups.iter().zip(input.hidden);
    let put_away = put_away.filter(|(_, is_hidden)| **is_hidden);
    let put_away: HashSet<_> = put_away.map(|(group, _)| *group).collect();
    let mut free = (1..=i32::MAX).filter(|group| !put_away.contains(group));
    let mut known = BTreeMap::new();
    let faces = (0..).zip(input.groups).zip(input.hidden);
    let groups = faces.map(|((face, old), is_hidden)| {
        if *is_hidden {
            return *old;
        }
        let group = known.entry(number(face));
        *group.or_insert_with(|| free.next().unwrap_or(i32::MAX))
    });
    SculptEdit::Groups(groups.collect())
}

/// Puts neighbors together.
///
/// # Arguments
///
/// * `input` - The mesh.
/// * `is_same` - Whether an edge has the same group on both sides, from the edge and its two faces.
fn between(input: &SculptInput, is_same: impl Fn([u32; 3]) -> bool) -> SculptEdit {
    let edges = 0..input.mesh.count(Domain::Edge) as u32;
    let links = edges.flat_map(|edge| {
        let faces: Vec<_> = input.topology.edge_faces(edge).collect();
        let pairs = faces.windows(2).map(|pair| [edge, pair[0], pair[1]]);
        pairs.collect::<Vec<_>>()
    });
    let links = links.filter(|link| is_same(*link)).map(|[_, a, b]| [a, b]);
    let found = groups(input.groups.len(), links);
    number(input, |face| found[face as usize])
}

/// Puts neighbors together, up to the edges that are marked.
///
/// # Arguments
///
/// * `input` - The mesh.
/// * `name` - The one of the values of the edges.
/// * `is_marked` - Whether a value separates two groups.
///
/// # Errors
///
/// Fails if no edge is marked.
fn up_to<T: AttributeValue>(
    input: &SculptInput,
    name: &str,
    is_marked: impl Fn(T) -> bool,
) -> Result<SculptEdit, &'static str> {
    let marks = input.mesh.values::<T>(Domain::Edge, name);
    let marks = marks.filter(|marks| marks.iter().any(|mark| is_marked(*mark)));
    let marks = marks.ok_or("No edge is marked")?;
    Ok(between(input, |[edge, ..]| {
        !is_marked(marks[edge as usize])
    }))
}

/// Gives the groups other numbers, and so other colors. Those that are put away change too, as a part of a group can be.
///
/// # Arguments
///
/// * `input` - The mesh, with its groups.
///
/// # Errors
///
/// Fails if there is no group.
fn other_numbers(input: &SculptInput) -> Result<SculptEdit, &'static str> {
    /// How many numbers a group can start from.
    const STARTS: u32 = 1009;
    let start = (input.seed % STARTS) as i32;
    let mut known = BTreeMap::new();
    let groups = input.groups.iter().map(|group| {
        let next = start + known.len() as i32 + 1;
        match *group {
            0 => 0,
            group => *known.entry(group).or_insert(next),
        }
    });
    match input.groups.iter().any(|group| *group != 0) {
        true => Ok(SculptEdit::Groups(groups.collect())),
        false => Err("No face is in a group"),
    }
}
