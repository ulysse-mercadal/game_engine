use editor_api::egui::ecolor::{hsv_from_rgb, rgb_from_hsv};
use editor_api::ui_kit::Icon;
use glam::{Vec3, Vec4};
use sculpt_editor_types::SculptFilterKind;
use sculpt_types::{ColorFilter, ColorFilterInput, FilterEffect, FilterWay};

/// The filters that change the colors. Those that adjust them leave what was not painted.
pub const ALL: [SculptFilterKind; 10] = [
    at_once(
        "sculpt.color_fill",
        "Fill",
        "Covers everything with the color, or uncovers it",
        fill,
    ),
    at_once(
        "sculpt.color_hue",
        "Hue",
        "Turns the colors around the wheel",
        |input| {
            adjust_look(input, |[hue, saturation, value]| {
                [(hue + input.amount).rem_euclid(1.0), saturation, value]
            })
        },
    ),
    at_once(
        "sculpt.color_saturation",
        "Saturation",
        "Makes the colors livelier",
        |input| {
            adjust_look(input, |[hue, saturation, value]| {
                [hue, saturation * stronger(input), value]
            })
        },
    ),
    at_once(
        "sculpt.color_value",
        "Value",
        "Makes the colors stronger",
        |input| adjust(input, |color| color * stronger(input)),
    ),
    at_once(
        "sculpt.color_brightness",
        "Brightness",
        "Brings the colors closer to white",
        |input| adjust(input, |color| color + input.amount),
    ),
    at_once(
        "sculpt.color_contrast",
        "Contrast",
        "Moves dark and light colors apart",
        |input| adjust(input, |color| (color - MIDDLE) * stronger(input) + MIDDLE),
    ),
    SculptFilterKind {
        way: FilterWay::ByPasses,
        goals: None,
        ..at_once(
            "sculpt.color_smooth",
            "Smooth the colors",
            "Mixes each color with those around",
            |input| input.now.lerp(input.around, input.amount),
        )
    },
    at_once(
        "sculpt.color_red",
        "Red",
        "Adds red to the colors",
        |input| adjust(input, |color| color + Vec3::X * input.amount),
    ),
    at_once(
        "sculpt.color_green",
        "Green",
        "Adds green to the colors",
        |input| adjust(input, |color| color + Vec3::Y * input.amount),
    ),
    at_once(
        "sculpt.color_blue",
        "Blue",
        "Adds blue to the colors",
        |input| adjust(input, |color| color + Vec3::Z * input.amount),
    ),
];

/// The light that more contrast leaves as it is.
const MIDDLE: f32 = 0.5;

/// A filter that is done at once.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `help` - What it does, in a few words.
/// * `effect` - What it does.
const fn at_once(
    id: &'static str,
    label: &'static str,
    help: &'static str,
    effect: ColorFilter,
) -> SculptFilterKind {
    SculptFilterKind {
        id,
        label,
        help,
        icon: Icon::Material,
        order: 0,
        uses_pivot: false,
        way: FilterWay::AtOnce,
        goals: None,
        effect: FilterEffect::Color(effect),
    }
}

/// Goes toward the color that the user chose, or toward no color below 0.
///
/// # Arguments
///
/// * `input` - The vertex.
fn fill(input: &ColorFilterInput) -> Vec4 {
    let goal = if input.amount < 0.0 {
        Vec4::ZERO
    } else {
        input.chosen
    };
    input.now.lerp(goal, input.amount.abs().min(1.0))
}

/// What to multiply with for an amount of 1 to double it, and one of -1 to remove it.
///
/// # Arguments
///
/// * `input` - Has the amount.
fn stronger(input: &ColorFilterInput) -> f32 {
    (1.0 + input.amount).max(0.0)
}

/// Changes a color, and covers as much with it.
///
/// # Arguments
///
/// * `input` - The vertex.
/// * `change` - Gives the new light of the color, from the one that it would have if it hid all that is below.
fn adjust(input: &ColorFilterInput, change: impl Fn(Vec3) -> Vec3) -> Vec4 {
    let cover = input.now.w;
    if cover == 0.0 || input.amount == 0.0 {
        return input.now;
    }
    let color = change(input.now.truncate() / cover);
    (color.clamp(Vec3::ZERO, Vec3::ONE) * cover).extend(cover)
}

/// The same with the hue, the saturation and the value, from 0 to 1.
///
/// # Arguments
///
/// * `input` - The vertex.
/// * `change` - Gives the new ones.
fn adjust_look(input: &ColorFilterInput, change: impl Fn([f32; 3]) -> [f32; 3]) -> Vec4 {
    adjust(input, |color| {
        let (hue, saturation, value) = hsv_from_rgb(color.to_array());
        let [hue, saturation, value] = change([hue, saturation, value]);
        rgb_from_hsv((hue, saturation.min(1.0), value)).into()
    })
}
