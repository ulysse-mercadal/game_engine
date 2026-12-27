use crate::shared::rate;
use editor_api::ui_kit::Icon;
use glam::Vec3;
use sculpt_editor_types::{BrushFamily, PlaneUse, SculptBrushKind, SculptDefaults};
use sculpt_types::{Dab, Mark, SculptSample, VertexShape};

const BASE: SculptBrushKind = SculptBrushKind {
    plane_use: PlaneUse::Nothing,
    ..SculptBrushKind::new(BrushFamily {
        id: "sculpt.mark",
        label: "Protect and group",
        order: 45,
    })
};

/// The brushes that choose what the others leave as it is.
pub const ALL: [SculptBrushKind; 4] = [
    SculptBrushKind {
        id: "sculpt.mask",
        label: "Mask",
        help: "Protects from the other brushes",
        icon: Icon::Mask,
        mark: Some(Mark::Mask(|_, dab| rate(dab))),
        with_shift: "sculpt.smooth_mask",
        ways: Some(["Protect", "Release"]),
        defaults: SculptDefaults {
            strength: 1.0,
            ..SculptDefaults::USUAL
        },
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.smooth_mask",
        label: "Soften",
        help: "Softens the border of the mask",
        icon: Icon::Smooth,
        mark: Some(Mark::Mask(|sample, dab| {
            (sample.around - sample.now) * dab.strength
        })),
        with_shift: "sculpt.smooth_mask",
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.group",
        label: "Group",
        help: "Puts faces together, in a color",
        icon: Icon::Group,
        mark: Some(Mark::Group),
        ways: Some(["New", "Go on"]),
        with_shift: "sculpt.relax_groups",
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.relax_groups",
        label: "Relax",
        help: "Makes the borders of groups even",
        icon: Icon::Curve,
        effect: along_border,
        reads_groups: true,
        passes: 4,
        with_shift: "sculpt.relax_groups",
        ..BASE
    },
];

/// Brings a vertex between its neighbors along the border of a group, without leaving the surface.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
fn along_border(sample: &SculptSample, dab: &Dab) -> Vec3 {
    let VertexShape {
        position, normal, ..
    } = sample.now;
    let way = sample.along_groups.map(|middle| middle - position);
    let way = way.unwrap_or_default();
    (way - normal * way.dot(normal)) * dab.strength.abs()
}
