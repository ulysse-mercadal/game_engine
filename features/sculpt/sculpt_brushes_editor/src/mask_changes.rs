use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use glam::Vec3;
use mesh_tools_types::{in_parallel, parts, random};
use sculpt_editor_types::{MaskChange, MaskGroup};
use sculpt_types::MaskInput;

/// How much a change of contrast multiplies the distance to the middle.
const CONTRAST: f32 = 1.5;

/// The changes of a whole mask, by group.
pub const ALL: [MaskChange; 13] = [
    change(
        "sculpt.mask_all",
        "Protect everything",
        MaskGroup::Whole,
        |input| vec![1.0; input.mask.len()],
    ),
    MaskChange {
        shortcut: Some(KeyboardShortcut::new(Modifiers::ALT, Key::M)),
        ..change(
            "sculpt.mask_none",
            "Release everything",
            MaskGroup::Whole,
            |input| vec![0.0; input.mask.len()],
        )
    },
    MaskChange {
        shortcut: Some(KeyboardShortcut::new(Modifiers::COMMAND, Key::I)),
        ..change("sculpt.mask_invert", "Invert", MaskGroup::Whole, |input| {
            each(input, |_, value| 1.0 - value)
        })
    },
    change(
        "sculpt.mask_smooth",
        "Smooth out",
        MaskGroup::Mask,
        |input| each(input, |vertex, value| (value + input.around(vertex)) / 2.0),
    ),
    change("sculpt.mask_sharpen", "Harden", MaskGroup::Mask, |input| {
        each(input, |vertex, value| value * 2.0 - input.around(vertex))
    }),
    change("sculpt.mask_grow", "Grow", MaskGroup::Mask, |input| {
        each(input, |vertex, value| {
            let around = input.neighbors(vertex).map(|it| input.mask[it as usize]);
            around.fold(value, f32::max)
        })
    }),
    change("sculpt.mask_shrink", "Shrink", MaskGroup::Mask, |input| {
        each(input, |vertex, value| {
            let around = input.neighbors(vertex).map(|it| input.mask[it as usize]);
            around.fold(value, f32::min)
        })
    }),
    change(
        "sculpt.mask_more_contrast",
        "More contrast",
        MaskGroup::Mask,
        |input| each(input, |_, value| (value - 0.5) * CONTRAST + 0.5),
    ),
    change(
        "sculpt.mask_less_contrast",
        "Less contrast",
        MaskGroup::Mask,
        |input| each(input, |_, value| (value - 0.5) / CONTRAST + 0.5),
    ),
    change(
        "sculpt.mask_hollows",
        "From the hollows",
        MaskGroup::Shape,
        hollows,
    ),
    change(
        "sculpt.mask_borders",
        "From the borders",
        MaskGroup::Shape,
        |input| {
            each(input, |vertex, _| {
                let mut edges = input.topology.vertex_edges(vertex).iter();
                let is_border = edges.any(|edge| input.topology.edge_faces(*edge).count() == 1);
                f32::from(u8::from(is_border))
            })
        },
    ),
    change(
        "sculpt.mask_random",
        "At random, by vertex",
        MaskGroup::Chance,
        |input| each(input, |vertex, _| chance(vertex, input.seed)),
    ),
    change(
        "sculpt.mask_random_parts",
        "At random, by part",
        MaskGroup::Chance,
        |input| {
            let parts = parts(input.mesh);
            each(input, |vertex, _| {
                chance(parts[vertex as usize], input.seed)
            })
        },
    ),
];

/// A change without a shortcut.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `group` - Those that it is shown with.
/// * `change` - What it does.
const fn change(
    id: &'static str,
    label: &'static str,
    group: MaskGroup,
    change: fn(&MaskInput) -> Vec<f32>,
) -> MaskChange {
    MaskChange {
        id,
        label,
        order: 0,
        group,
        shortcut: None,
        change,
    }
}

/// A new mask, from 0 to 1.
///
/// # Arguments
///
/// * `input` - The mesh, with its mask.
/// * `value` - Gives the new value of a vertex, from its value now.
fn each(input: &MaskInput, value: impl Fn(u32, f32) -> f32 + Sync) -> Vec<f32> {
    in_parallel(input.mask.len(), |vertex| {
        value(vertex as u32, input.mask[vertex]).clamp(0.0, 1.0)
    })
}

/// A number from 0 to 1 that looks random.
///
/// # Arguments
///
/// * `element` - What it is for.
/// * `seed` - Another one gives other numbers.
fn chance(element: u32, seed: u32) -> f32 {
    (random(element, seed) >> 40) as f32 / (1 << 24) as f32
}

/// Protects what is lower than the surface around.
///
/// # Arguments
///
/// * `input` - The mesh.
fn hollows(input: &MaskInput) -> Vec<f32> {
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
