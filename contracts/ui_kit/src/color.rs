use crate::eyedropper::{eyedropper, eyedropper_width};
use crate::number::Edited;
use crate::paint::{field, ink, input, line_text};
use crate::picker::picker;
use crate::text::{Written, is_written, write};
use crate::tr;
use crate::{SEVERAL, Theme, size, tr_with};
use egui::{
    Align2, Color32, FontId, Frame, Popup, PopupCloseBehavior, Rect, Role, Sense, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};

/// A color as the screen shows it. The dot opens a picker, the code can be written, and an
/// eyedropper takes the color of something in the window.
pub fn color(
    ui: &mut Ui,
    name: &str,
    value: impl Into<Option<[u8; 3]>>,
) -> Option<Edited<[u8; 3]>> {
    let value = value.into();
    let space = vec2(ui.available_width(), size::FIELD);
    let (_, area) = ui.allocate_space(space);
    let written = code(ui, name, area, value);
    let taken = eyedropper(ui, name, area).filter(|new| Some(*new) != value);
    let picked = dot(ui, name, area, value);
    picked.or(written.or(taken).map(|value| Edited {
        value,
        gesture: None,
    }))
}

fn code(ui: &mut Ui, name: &str, area: Rect, value: Option<[u8; 3]>) -> Option<[u8; 3]> {
    let id = ui.scope_id().with(("color", name));
    let text = value.map_or_else(|| tr(SEVERAL).to_owned(), code_of);
    let inside = area
        .with_min_x(area.left() + 28.0)
        .with_max_x(area.right() - eyedropper_width());
    let font = FontId::monospace(11.0);
    if is_written(ui, id) {
        input(ui, area, false);
        let (_, _, written) = write(ui, id, inside, &text, font);
        let Written::Done(text) = written else {
            return None;
        };
        return parse(&text).filter(|new| Some(*new) != value);
    }
    let response = ui.interact(area, id, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        let mut info = WidgetInfo::text_edit(enabled, &text, &text, "");
        info.label = Some(name.to_owned());
        info
    });
    if response.clicked() {
        response.request_focus();
    }
    field(ui, area, &response);
    line_text(ui, inside, &text, font, ink(ui), Align2::LEFT_CENTER);
    None
}

fn dot(ui: &mut Ui, name: &str, area: Rect, value: Option<[u8; 3]>) -> Option<Edited<[u8; 3]>> {
    let center = pos2(area.left() + 13.0, area.center().y);
    let place = Rect::from_center_size(center, Vec2::splat(18.0));
    let id = ui.scope_id().with(("dot", name));
    let response = ui.interact(place, id, Sense::click());
    let enabled = ui.is_enabled();
    let label = tr_with("Choose the color: {name}", &[("name", &name)]);
    response.widget_info(|| WidgetInfo::labeled(Role::ColorWell, enabled, &label));
    let shown = value.map_or(Theme::of(ui).button, |[red, green, blue]| {
        Color32::from_rgb(red, green, blue)
    });
    let faded = if enabled { 1.0 } else { 0.5 };
    ui.painter()
        .circle_filled(center, 9.0, shown.gamma_multiply(faded));
    if response.has_focus() {
        ui.painter()
            .circle_stroke(center, 11.0, Theme::of(ui).focus());
    }
    let popup = Popup::menu(&response).close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    let popup = popup.gap(6.0).show(|ui| {
        let margin = Frame::new().inner_margin(8.0);
        margin
            .show(ui, |ui| picker(ui, value.unwrap_or([255; 3])))
            .inner
    });
    let picked = popup.and_then(|popup| popup.inner);
    // The last change may come along with the release.
    let is_held = ui.input(|input| input.pointer.any_down() || input.pointer.any_released());
    picked.map(|value| Edited {
        value,
        gesture: is_held.then_some(id),
    })
}

/// Such as `#FFC586`.
pub(crate) fn code_of([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02X}{green:02X}{blue:02X}")
}

/// Reads `#FFC586`, with or without the `#`.
fn parse(text: &str) -> Option<[u8; 3]> {
    let digits = text.trim().trim_start_matches('#');
    let is_code = digits.len() == 6 && digits.bytes().all(|it| it.is_ascii_hexdigit());
    let color = u32::from_str_radix(digits, 16).ok().filter(|_| is_code)?;
    let [_, red, green, blue] = color.to_be_bytes();
    Some([red, green, blue])
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn only_complete_codes_are_colors() {
        assert_eq!(parse("#FFC586"), Some([255, 197, 134]));
        assert_eq!(parse(" 00ff10 "), Some([0, 255, 16]));
        for text in ["", "#FFF", "+12345", "#GG0000", "é1234"] {
            assert_eq!(parse(text), None, "{text}");
        }
    }
}
