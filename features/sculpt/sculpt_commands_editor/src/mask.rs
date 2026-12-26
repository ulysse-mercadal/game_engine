use crate::shared::chance;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::Icon;
use glam::Vec3;
use mesh_tools_types::{in_parallel, parts};
use sculpt_editor_types::{CommandChange, CommandKind, CommandMenu, SculptCommand};
use sculpt_types::{SculptEdit, SculptInput};

const MENU: CommandMenu = CommandMenu {
    id: "sculpt.mask",
    label: "Mask",
    icon: Icon::Mask,
    order: 10,
};

/// How much a change of contrast multiplies the distance to the middle.
const CONTRAST: f32 = 1.5;

/// The commands of the mask.
pub const ALL: [SculptCommand; 15] = [
    whole("sculpt.mask_all", "Protect everything", |input| {
        each(input, |_, _| 1.0)
    }),
    whole("sculpt.mask_none", "Release everything", |input| {
        each(input, |_, _| 0.0)
    })
    .with(KeyboardShortcut::new(Modifiers::ALT, Key::M)),
    whole("sculpt.mask_invert", "Invert", |input| {
        each(input, |_, value| 1.0 - value)
    })
    .with(KeyboardShortcut::new(Modifiers::COMMAND, Key::I)),
    adjust("sculpt.mask_smooth", "Smooth out", |input| {
        each(input, |vertex, value| (value + input.around(vertex)) / 2.0)
    }),
    adjust("sculpt.mask_sharpen", "Harden", |input| {
        each(input, |vertex, value| value * 2.0 - input.around(vertex))
    }),
    adjust("sculpt.mask_grow", "Grow", |input| spread(input, f32::max)),
    adjust("sculpt.mask_shrink", "Shrink", |input| {
        spread(input, f32::min)
    }),
    adjust("sculpt.mask_more_contrast", "More contrast", |input| {
        each(input, |_, value| (value - 0.5) * CONTRAST + 0.5)
    }),
    adjust("sculpt.mask_less_contrast", "Less contrast", |input| {
        each(input, |_, value| (value - 0.5) / CONTRAST + 0.5)
    }),
    from_shape("sculpt.mask_hollows", "From the hollows", hollows),
    from_shape("sculpt.mask_borders", "From the borders", |input| {
        at_edges(input, |faces| faces.len() == 1)
    }),
    from_shape(
        "sculpt.mask_group_borders",
        "From the borders of the groups",
        |input| {
            let group = |face: &u32| input.groups[*face as usize];
            at_edges(input, |faces| {
                faces.iter().any(|face| group(face) != group(&faces[0]))
            })
        },
    ),
    at_random("sculpt.mask_random", "At random, by vertex", |input| {
        each(input, |vertex, _| chance(vertex, input.seed))
    }),
    at_random(
        "sculpt.mask_random_groups",
        "At random, by group",
        |input| {
            each(input, |vertex, _| {
                let faces = input.topology.vertex_faces(vertex);
                let group = faces.map(|face| input.groups[face as usize]).max();
                chance(group.unwrap_or(0) as u32, input.seed)
            })
        },
    ),
    at_random("sculpt.mask_random_parts", "At random, by part", |input| {
        let parts = parts(input.mesh);
        each(input, |vertex, _| {
            chance(parts[vertex as usize], input.seed)
        })
    }),
];

/// A command that does the same to all the vertices.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `change` - What it does.
const fn whole(id: &'static str, label: &'static str, change: CommandChange) -> SculptCommand {
    SculptCommand::new(id, label, MENU, CommandKind::Whole, change)
}

/// A command that changes the mask a little.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `change` - What it does.
const fn adjust(id: &'static str, label: &'static str, change: CommandChange) -> SculptCommand {
    SculptCommand::new(id, label, MENU, CommandKind::Adjust, change)
}

/// A command that makes another mask from the shape of the mesh.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `change` - What it does.
const fn from_shape(id: &'static str, label: &'static str, change: CommandChange) -> SculptCommand {
    SculptCommand::new(id, label, MENU, CommandKind::New, change)
}

/// A command that makes another mask at random.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `change` - What it does.
const fn at_random(id: &'static str, label: &'static str, change: CommandChange) -> SculptCommand {
    SculptCommand::new(id, label, MENU, CommandKind::Chance, change)
}

/// A new mask, from 0 to 1.
///
/// # Arguments
///
/// * `input` - The mesh, with its mask.
/// * `value` - Gives the new value of a vertex, from its value now.
fn each(
    input: &SculptInput,
    value: impl Fn(u32, f32) -> f32 + Sync,
) -> Result<SculptEdit, &'static str> {
    let mask = in_parallel(input.mask.len(), |vertex| {
        value(vertex as u32, input.mask[vertex]).clamp(0.0, 1.0)
    });
    Ok(SculptEdit::Mask(mask))
}

/// A mask that goes one edge further.
///
/// # Arguments
///
/// * `input` - The mesh, with its mask.
/// * `choose` - Which one of two values to keep.
fn spread(input: &SculptInput, choose: fn(f32, f32) -> f32) -> Result<SculptEdit, &'static str> {
    each(input, |vertex, value| {
        let around = input.neighbors(vertex).map(|it| input.mask[it as usize]);
        around.fold(value, choose)
    })
}

/// Protects the ends of some of the edges.
///
/// # Arguments
///
/// * `input` - The mesh.
/// * `is_taken` - Whether to take an edge, from its faces. There is at least one.
fn at_edges(
    input: &SculptInput,
    is_taken: impl Fn(&[u32]) -> bool + Sync,
) -> Result<SculptEdit, &'static str> {
    each(input, |vertex, _| {
        let mut edges = input.topology.vertex_edges(vertex).iter();
        let is_found = edges.any(|edge| {
            let faces: Vec<_> = input.topology.edge_faces(*edge).collect();
            !faces.is_empty() && is_taken(&faces)
        });
        f32::from(u8::from(is_found))
    })
}

/// Protects what is lower than the surface around.
///
/// # Arguments
///
/// * `input` - The mesh.
fn hollows(input: &SculptInput) -> Result<SculptEdit, &'static str> {
    /// How deep a vertex is for all of it to count, in lengths of the edges around.
    const DEEP: f32 = 0.25;
    let positions = input.mesh.positions();
    each(input, |vertex, _| {
        let faces = input.topology.vertex_faces(vertex);
        let normal: Vec3 = faces.map(|face| input.mesh.face_normal(face)).sum();
        let place = positions[vertex as usize];
        let ways = input.neighbors(vertex);
        let ways = ways.map(|other| positions[other as usize] - place);
        let (way, length) = ways.fold((Vec3::ZERO, 0.0), |(sum, length), way| {
            (sum + way, length + way.length())
        });
        let height = way.dot(normal.normalize_or_zero());
        height / (length * DEEP).max(f32::MIN_POSITIVE)
    })
}
