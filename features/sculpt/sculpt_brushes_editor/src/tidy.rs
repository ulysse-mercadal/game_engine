use editor_api::ui_kit::Icon;
use sculpt_editor_types::{BrushFamily, DetailUse, PlaneUse, SculptBrushKind};

const BASE: SculptBrushKind = SculptBrushKind {
    plane_use: PlaneUse::Nothing,
    ..SculptBrushKind::new(BrushFamily {
        id: "sculpt.tidy",
        label: "Tidy the mesh",
        order: 50,
    })
};

/// The brushes that change the faces and leave the shape as it is.
pub const ALL: [SculptBrushKind; 1] = [SculptBrushKind {
    id: "sculpt.density",
    label: "Density",
    help: "Adds or removes triangles",
    icon: Icon::Grid,
    detail: DetailUse::Only,
    ..BASE
}];
