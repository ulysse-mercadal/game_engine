use crate::expression::evaluate;
use crate::paint::{field, ink, input, line_text, outline, pill, text_width};
use crate::text::{Written, is_written, write};
use crate::{CHEVRON, Icon, SEVERAL, SEVERAL_NUMBERS, Theme, size, tr};
use egui::{
    Align2, Color32, CursorIcon, FontId, Id, Key, Rect, Response, RichText, Sense, Tooltip, Ui,
    WidgetInfo, pos2, vec2,
};
use std::ops::RangeInclusive;

/// How to show a number.
#[derive(Clone, Debug)]
pub struct Number {
    /// Written after the value.
    pub unit: &'static str,
    pub decimals: usize,
    /// How much a point of mouse movement changes the value.
    pub speed: f64,
    /// A drag only stops on multiples of it.
    pub step: Option<f64>,
    /// A value outside is brought back when it is edited.
    pub range: RangeInclusive<f64>,
    /// Shows where the value is in the range, which must have two ends.
    pub has_gauge: bool,
}

impl Default for Number {
    fn default() -> Self {
        Self {
            unit: "",
            decimals: 2,
            speed: 0.01,
            step: None,
            range: f64::NEG_INFINITY..=f64::INFINITY,
            has_gauge: false,
        }
    }
}

/// A new value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edited<T> {
    pub value: T,
    /// Set while the mouse is held, when more changes are likely to follow.
    pub gesture: Option<Id>,
}

/// A number to change. Dragging it is ten times slower with shift. A double click lets
/// the user write a number, or an operation. Escape takes back what a drag did.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `name` - What the number is.
/// * `value` - The number. `None` if several things differ.
/// * `options` - How to show it.
pub fn number(
    ui: &mut Ui,
    name: &str,
    value: impl Into<Option<f64>>,
    options: &Number,
) -> Option<Edited<f64>> {
    let id = ui.scope_id().with(("number", name));
    let space = vec2(ui.available_width(), size::FIELD);
    let (_, area) = ui.allocate_space(space);
    show(ui, id, area, name, value.into(), options, None)
}

/// A letter in front of a number that shares its field with others.
#[derive(Clone, Copy)]
pub struct Letter {
    pub text: &'static str,
    pub color: Color32,
}

/// Draws a number in an area that is already chosen.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `id` - The id of the field.
/// * `area` - The field.
/// * `name` - What the number is.
/// * `value` - The number. `None` if several things differ.
/// * `options` - How to show it.
/// * `letter` - The letter before the number, if any.
pub fn show(
    ui: &mut Ui,
    id: Id,
    area: Rect,
    name: &str,
    value: Option<f64>,
    options: &Number,
    letter: Option<Letter>,
) -> Option<Edited<f64>> {
    let edited = match is_written(ui, id) {
        true => edit(ui, id, area, value, options),
        false => rest(ui, id, area, name, value, options, letter),
    };
    if let Some(letter) = letter {
        let color = if ui.is_enabled() {
            letter.color
        } else {
            Theme::of(ui).disabled
        };
        let center = pos2(area.left() + 12.0, area.center().y);
        let place = Rect::from_center_size(center, vec2(12.0, area.height()));
        let font = crate::semibold(11.0);
        line_text(ui, place, letter.text, font, color, Align2::CENTER_CENTER);
    }
    edited
}

/// Lets the user write the number. Returns the new one once it is accepted.
///
/// A text that did not change gives nothing, because rounding what was only shown would
/// change the number.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `id` - The id of the field.
/// * `area` - The field.
/// * `value` - The number. `None` if several things differ.
/// * `options` - How to show it.
fn edit(
    ui: &mut Ui,
    id: Id,
    area: Rect,
    value: Option<f64>,
    options: &Number,
) -> Option<Edited<f64>> {
    input(ui, area, false);
    let mut inside = area.shrink2(vec2(12.0, 0.0));
    let font = FontId::monospace(11.0);
    if area.width() < 100.0 {
        inside = area
            .with_min_x(area.left() + 18.0)
            .with_max_x(area.right() - 3.0);
    } else if !options.unit.is_empty() {
        unit(ui, inside, options.unit);
        inside.max.x -= text_width(ui, options.unit, font.clone()) + 6.0;
    }
    let initial = value.map_or_else(String::new, |value| written(value, options));
    let (response, text, written) = write(ui, id, inside, &initial, font);
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::drag_value(enabled, value.unwrap_or(f64::NAN)));
    let is_plain = text.trim().parse::<f64>().is_ok();
    if !text.is_empty() && (!is_plain || evaluate(&text).is_none()) {
        show_result(ui, id, area, &text, options);
    }
    let Written::Done(text) = written else {
        return None;
    };
    let result = evaluate(&text).filter(|_| text != initial)?;
    let result = clamp(result, &options.range);
    (Some(result) != value).then_some(Edited {
        value: result,
        gesture: None,
    })
}

/// Shows what an operation gives, below the field.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `id` - The id of the field.
/// * `area` - The field.
/// * `text` - What the user has written so far.
/// * `options` - How to show it.
fn show_result(ui: &Ui, id: Id, area: Rect, text: &str, options: &Number) {
    let theme = Theme::of(ui);
    let result = match evaluate(text) {
        Some(result) => {
            let result = format_number(result, options.decimals);
            RichText::new(format!("= {result} {}", options.unit)).color(theme.text)
        }
        None => RichText::new(tr("Unfinished calculation")).color(theme.error),
    };
    let (ctx, layer) = (ui.ctx().clone(), ui.layer_id());
    let below = area.translate(vec2(0.0, 2.0));
    Tooltip::always_open(ctx, layer, id.with("result"), below).show(|ui| {
        ui.label(result.monospace());
        let help = RichText::new(tr("Enter to accept, Escape to cancel")).small();
        ui.label(help.color(theme.muted));
    });
}

/// Draws the number while nobody writes it, and follows its drag.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `id` - The id of the field.
/// * `area` - The field.
/// * `name` - What the number is.
/// * `value` - The number. `None` if several things differ.
/// * `options` - How to show it.
/// * `letter` - The letter before the number, if any.
fn rest(
    ui: &mut Ui,
    id: Id,
    area: Rect,
    name: &str,
    value: Option<f64>,
    options: &Number,
    letter: Option<Letter>,
) -> Option<Edited<f64>> {
    let response = ui.interact(area, id, Sense::click_and_drag());
    let response = response.on_hover_cursor(CursorIcon::ResizeHorizontal);
    if response.double_clicked() {
        response.request_focus();
    }
    let edited = value.and_then(|value| drag(ui, &response, value, options));
    let shown = edited.map(|edited| edited.value).or(value);
    let is_hovered = ui.is_enabled() && (response.hovered() || response.dragged());
    let mut inside = area.shrink2(vec2(12.0, 0.0));
    if letter.is_some() {
        inside = area.with_min_x(area.left() + 17.0);
        if is_hovered {
            pill(ui, area, Theme::of(ui).hover);
        }
    } else {
        field(ui, area, &response);
        if let Some(shown) = shown {
            gauge(ui, area, shown, options);
        }
        if is_hovered {
            arrows(ui, area);
            inside = inside.shrink2(vec2(8.0, 0.0));
        }
    }
    match shown {
        Some(shown) => draw_value(ui, inside, shown, options, letter.is_some()),
        None => {
            let font = FontId::monospace(11.0);
            let align = Align2::RIGHT_CENTER;
            line_text(ui, inside, SEVERAL_NUMBERS, font, ink(ui), align);
        }
    }
    describe(ui, &response, name, shown, options);
    edited
}

/// Shows that a field can be dragged to both sides.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - The field.
fn arrows(ui: &Ui, area: Rect) {
    outline(ui, area, (1.0, Theme::of(ui).outline));
    let color = Theme::of(ui).secondary;
    let (left, right) = (area.left_center(), area.right_center());
    Icon::ChevronLeft.paint(ui, left + vec2(12.0, 0.0), CHEVRON, color);
    Icon::ChevronRight.paint(ui, right - vec2(12.0, 0.0), CHEVRON, color);
}

/// Tells screen readers about a field.
///
/// # Arguments
///
/// * `ui` - Where the field is.
/// * `response` - The field.
/// * `name` - What the number is.
/// * `shown` - The number. `None` if several things differ.
/// * `options` - How to show it.
fn describe(ui: &Ui, response: &Response, name: &str, shown: Option<f64>, options: &Number) {
    let known = shown.unwrap_or(f64::NAN);
    response.widget_info(|| WidgetInfo::drag_value(ui.is_enabled(), known));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(name);
        node.set_value(shown.map_or_else(
            || tr(SEVERAL).to_owned(),
            |shown| format_number(shown, options.decimals),
        ));
    });
}

/// Follows the drag of a number. Returns the new one when it changes.
///
/// The exact value is kept apart, because the one that is dragged is rounded, here or by
/// the caller. Escape is looked at first, because egui may already have ended the drag in
/// the frame where it is pressed.
///
/// # Arguments
///
/// * `ui` - Where the field is.
/// * `response` - What the user does with the field.
/// * `value` - The number now.
/// * `options` - How to show it.
fn drag(ui: &Ui, response: &Response, value: f64, options: &Number) -> Option<Edited<f64>> {
    let exact = response.id.with("exact");
    let first = response.id.with("first");
    if response.drag_started() {
        ui.data_mut(|data| data.insert_temp(first, value));
    }
    let is_cancelled = ui.input(|input| input.key_pressed(Key::Escape));
    if let Some(value) = ui
        .data(|data| data.get_temp(first))
        .filter(|_| is_cancelled)
    {
        ui.ctx().stop_dragging();
        ui.data_mut(|data| data.remove::<f64>(first));
        return Some(Edited {
            value,
            gesture: Some(response.id),
        });
    }
    if !response.dragged() {
        ui.data_mut(|data| {
            data.remove::<f64>(exact);
            data.remove::<f64>(first);
        });
        return None;
    }
    let moved = f64::from(response.drag_delta().x);
    if moved == 0.0 || !value.is_finite() {
        return None;
    }
    let is_slow = ui.input(|input| input.modifiers.shift);
    let speed = if is_slow { 0.1 } else { 1.0 } * options.speed;
    let start = ui.data(|data| data.get_temp::<f64>(exact)).unwrap_or(value);
    let moved = clamp(start + moved * speed, &options.range);
    ui.data_mut(|data| data.insert_temp(exact, moved));
    let rounded = clamp(round(moved, options, is_slow), &options.range);
    (rounded != value).then_some(Edited {
        value: rounded,
        gesture: Some(response.id),
    })
}

/// The closest value that a drag can give.
///
/// # Arguments
///
/// * `value` - The exact one.
/// * `options` - Its step, or how many decimals it has.
/// * `is_slow` - Whether shift is held. Without a step, it gives one more decimal.
fn round(value: f64, options: &Number, is_slow: bool) -> f64 {
    if let Some(step) = options.step {
        return (value / step).round() * step;
    }
    let decimals = options.decimals + usize::from(is_slow);
    let scale = 10_f64.powi(decimals as i32);
    (value * scale).round() / scale
}

/// Writes the number and its unit at the end of an area.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - Where to write.
/// * `value` - The number.
/// * `options` - How to show it.
/// * `is_unit_near` - Whether the unit is right after the number, as in a vector, and not
///   apart.
fn draw_value(ui: &Ui, area: Rect, value: f64, options: &Number, is_unit_near: bool) {
    let font = FontId::monospace(11.0);
    let mut space = area;
    if is_unit_near {
        let text = fitting(ui, area.width(), value, options, options.unit);
        line_text(ui, space, &text, font, ink(ui), Align2::RIGHT_CENTER);
        return;
    }
    if !options.unit.is_empty() {
        unit(ui, area, options.unit);
        space.max.x -= text_width(ui, options.unit, font.clone()) + 6.0;
    }
    let text = fitting(ui, space.width(), value, options, "");
    line_text(ui, space, &text, font, ink(ui), Align2::RIGHT_CENTER);
}

/// Writes a unit at the end of an area.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - Where to write.
/// * `unit` - The unit.
fn unit(ui: &Ui, area: Rect, unit: &str) {
    let theme = Theme::of(ui);
    let color = if ui.is_enabled() {
        theme.muted
    } else {
        theme.disabled
    };
    let font = FontId::monospace(11.0);
    line_text(ui, area, unit, font, color, Align2::RIGHT_CENTER);
}

/// The number with as many decimals as there is room for.
///
/// # Arguments
///
/// * `ui` - Where it will be written.
/// * `width` - The room for it.
/// * `value` - The number.
/// * `options` - How to show it.
/// * `unit` - What to write right after the number.
fn fitting(ui: &Ui, width: f32, value: f64, options: &Number, unit: &str) -> String {
    let decimals = shown_decimals(value, options.decimals);
    let texts = (0..=decimals).rev();
    let mut texts = texts.map(|decimals| format_number(value, decimals) + unit);
    let fits = |text: &String| text_width(ui, text, FontId::monospace(11.0)) <= width;
    let found = texts.find(fits);
    found.unwrap_or_else(|| format!("{value:.0e}"))
}

/// How many decimals to show. A small number gets more, or it would look like zero.
///
/// # Arguments
///
/// * `value` - The number.
/// * `wanted` - How many a usual number has.
fn shown_decimals(value: f64, wanted: usize) -> usize {
    let smallest = 10_f64.powi(-(wanted as i32));
    match value != 0.0 && value.abs() < smallest {
        true => wanted + 3,
        false => wanted,
    }
}

/// Writes a number. Zero never has a sign.
///
/// # Arguments
///
/// * `value` - The number.
/// * `decimals` - How many decimals to write.
fn format_number(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let is_zero = value.is_finite() && !text.contains(|digit: char| ('1'..='9').contains(&digit));
    match is_zero {
        true => text.trim_start_matches('-').to_owned(),
        false => text,
    }
}

/// The text to edit: every digit that counts, and no more.
///
/// # Arguments
///
/// * `value` - The number.
/// * `options` - How the number is shown.
fn written(value: f64, options: &Number) -> String {
    let scale = 10_f64.powi(options.decimals as i32 + 3);
    let rounded = (value * scale).round() / scale;
    match rounded == 0.0 {
        true => value.to_string(),
        false => rounded.to_string(),
    }
}

/// Fills the field up to where the value is between its limits.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - The field.
/// * `value` - The number.
/// * `options` - How to show it.
fn gauge(ui: &Ui, area: Rect, value: f64, options: &Number) {
    let (low, high) = (*options.range.start(), *options.range.end());
    if !options.has_gauge || !ui.is_enabled() {
        return;
    }
    let part = ((value - low) / (high - low)).clamp(0.0, 1.0) as f32;
    let end = area.left() + area.width() * part;
    let filled = ui.painter().with_clip_rect(area.with_max_x(end));
    let radius = area.height() / 2.0;
    filled.rect_filled(area, radius, Theme::of(ui).gauge);
}

/// Brings a value back between its limits.
///
/// # Arguments
///
/// * `value` - The value.
/// * `range` - The limits.
fn clamp(value: f64, range: &RangeInclusive<f64>) -> f64 {
    value.max(*range.start()).min(*range.end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_has_no_sign_and_small_numbers_are_seen() {
        assert_eq!(format_number(-0.001, 2), "0.00");
        assert_eq!(format_number(-0.1, 2), "-0.10");
        assert_eq!(format_number(f64::NEG_INFINITY, 2), "-inf");
        assert_eq!(shown_decimals(0.0004, 2), 5);
        assert_eq!(shown_decimals(0.5, 2), 2);
    }

    #[test]
    fn the_noise_of_small_floats_is_not_written() {
        let options = Number::default();
        assert_eq!(written(f64::from(0.1_f32), &options), "0.1");
        assert_eq!(written(1200.0, &options), "1200");
        assert_eq!(written(1e-9, &options), "0.000000001");
    }
}
