use editor_api::ui_kit::Icon;
use rig_editor_types::WeightBrushKind;

/// The brush that the others are made from.
const DRAW: WeightBrushKind = WeightBrushKind {
    id: "rig.draw",
    label: "Draw",
    icon: Icon::Brush,
    order: 0,
    effect: |sample| sample.chosen,
    has_weight: true,
    builds_up: None,
    is_quick: false,
};

/// The brushes of the plugin.
pub const ALL: [WeightBrushKind; 5] = [
    DRAW,
    WeightBrushKind {
        id: "rig.add",
        label: "Add",
        icon: Icon::Add,
        order: 10,
        effect: |sample| sample.weight + sample.chosen,
        ..DRAW
    },
    WeightBrushKind {
        id: "rig.subtract",
        label: "Subtract",
        icon: Icon::Remove,
        order: 20,
        effect: |sample| sample.weight - sample.chosen,
        ..DRAW
    },
    WeightBrushKind {
        id: "rig.blur",
        label: "Blur",
        icon: Icon::Blur,
        order: 30,
        effect: |sample| sample.around,
        has_weight: false,
        builds_up: Some(true),
        is_quick: true,
    },
    WeightBrushKind {
        id: "rig.average",
        label: "Average",
        icon: Icon::Spread,
        order: 40,
        effect: |sample| sample.below,
        has_weight: false,
        builds_up: Some(true),
        is_quick: false,
    },
];
