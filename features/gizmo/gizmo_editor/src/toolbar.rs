use editor_api::egui::{Sense, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{Icon, LARGE, Number, Theme, check_box, number, size, tool_choice, tr};
use editor_api::{ActionContext, ToolbarPart};
use scene_editor_types::{Axes, ToolSettings};

/// Whether handles follow the world or the object.
pub struct AxesChoice;

impl ToolbarPart for AxesChoice {
    fn order(&self) -> i32 {
        10
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        const NAMES: [&str; 2] = ["World", "Local"];
        const ICONS: [Icon; 2] = [Icon::World, Icon::Transform];
        let settings = ctx.session.get_or_default::<ToolSettings>();
        let current = usize::from(settings.axes.is_local());
        let (icon, names) = (ICONS[current], NAMES.map(tr));
        if let Some(chosen) = tool_choice(ui, icon, tr("Axes of the tools"), names[current], &names)
        {
            settings.axes = match chosen {
                1 => Axes::Local,
                _ => Axes::World,
            };
        }
    }
}

/// The steps that objects follow.
pub struct SnapControls;

impl ToolbarPart for SnapControls {
    fn order(&self) -> i32 {
        20
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let settings = ctx.session.get_or_default::<ToolSettings>();
        if check_box(ui, tr("Snap"), settings.is_snapping) {
            settings.is_snapping = !settings.is_snapping;
        }
        let (area, icon) = ui.allocate_exact_size(vec2(26.0, size::FIELD), Sense::hover());
        Icon::Magnet.paint(ui, area.center(), LARGE, Theme::of(ui).secondary);
        icon.on_hover_text(tr("Snap: move by steps"));
        let distance = Number {
            unit: "m",
            range: 0.01..=1000.0,
            ..Number::default()
        };
        step(
            ui,
            tr("Distance of a step"),
            &mut settings.snap.distance,
            &distance,
        );
        ui.add_space(4.0);
        let angle = Number {
            unit: "°",
            decimals: 0,
            speed: 0.2,
            range: 1.0..=180.0,
            ..Number::default()
        };
        step(ui, tr("Angle of a step"), &mut settings.snap.angle, &angle);
    }
}

/// Draws a number of the toolbar.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `name` - What the number is.
/// * `value` - The number to change.
/// * `options` - How to show it.
fn step(ui: &mut Ui, name: &str, value: &mut f32, options: &Number) {
    const WIDTH: f32 = 80.0;
    let (area, _) = ui.allocate_exact_size(vec2(WIDTH, size::FIELD), Sense::hover());
    let mut ui = ui.new_child(UiBuilder::new().max_rect(area));
    if let Some(edited) = number(&mut ui, name, f64::from(*value), options) {
        *value = edited.value as f32;
    }
}
