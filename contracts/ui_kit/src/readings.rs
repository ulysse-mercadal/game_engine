use crate::paint::{ink, line_text, text_width};
use crate::property::MARGIN;
use crate::{Theme, size};
use egui::{Align2, FontId, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};

/// Of the line with the names, and of the one with the values.
const LINE: f32 = 16.0;

/// Something that the program measures. The user cannot change it.
pub struct Reading<'a> {
    name: &'a str,
    value: String,
    help: String,
}

impl<'a> Reading<'a> {
    /// A value with its name.
    ///
    /// # Arguments
    ///
    /// * `name` - In the language of the user.
    /// * `value` - With its unit.
    pub fn new(name: &'a str, value: impl Into<String>) -> Self {
        Self {
            name,
            value: value.into(),
            help: String::new(),
        }
    }

    /// Says more when the mouse is over it.
    ///
    /// # Arguments
    ///
    /// * `text` - In the language of the user.
    pub fn help(mut self, text: impl Into<String>) -> Self {
        self.help = text.into();
        self
    }
}

/// Shows readings side by side, in a band that does not look like fields.
///
/// # Arguments
///
/// * `ui` - Where they are drawn.
/// * `all` - The readings, from left to right.
pub fn readings(ui: &mut Ui, all: &[Reading]) {
    let theme = Theme::of(ui);
    let space = vec2(ui.available_width(), LINE * 2.0 + 4.0);
    let (_, area) = ui.allocate_space(space);
    let inside = area
        .with_min_x(area.left() + MARGIN)
        .with_max_x(area.right() - size::GAP);
    let (names, values) = (FontId::proportional(10.5), FontId::monospace(11.0));
    let needed = |reading: &Reading| {
        let name = text_width(ui, reading.name, names.clone());
        name.max(text_width(ui, &reading.value, values.clone())) + size::GAP
    };
    let widths = columns(inside.width(), all.iter().map(needed).collect());
    let mut left = inside.left();
    for (reading, width) in all.iter().zip(widths) {
        let column = Rect::from_min_size(
            pos2(left, inside.top()),
            vec2(width - size::GAP, inside.height()),
        );
        left += width;
        let id = ui.scope_id().with(("reading", reading.name));
        let response = ui.interact(column, id, Sense::hover());
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Label, true, reading.name);
            info.current_text_value = Some(reading.value.clone());
            info
        });
        let top = column.with_max_y(column.top() + LINE);
        let align = Align2::LEFT_CENTER;
        line_text(ui, top, reading.name, names.clone(), theme.muted, align);
        let bottom = top.translate(vec2(0.0, LINE));
        let shown = line_text(ui, bottom, &reading.value, values.clone(), ink(ui), align);
        match (reading.help.is_empty(), shown.is_cut) {
            (false, _) => _ = response.on_hover_text(&reading.help),
            (true, true) => _ = response.on_hover_text(&reading.value),
            (true, false) => {}
        }
    }
}

/// The width of each column. They are equal when that is enough, so that they do not move while the
/// values change.
///
/// # Arguments
///
/// * `room` - The width of all of them.
/// * `needed` - What each one needs.
fn columns(room: f32, needed: Vec<f32>) -> Vec<f32> {
    let count = needed.len().max(1) as f32;
    let equal = room / count;
    if needed.iter().all(|width| *width <= equal) {
        return vec![equal; needed.len()];
    }
    let total: f32 = needed.iter().sum();
    let more = (room - total) / count;
    match more >= 0.0 {
        true => needed.iter().map(|width| width + more).collect(),
        false => needed.iter().map(|width| width * room / total).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::columns;

    #[test]
    fn columns_are_equal_unless_one_needs_more() {
        assert_eq!(columns(90.0, vec![10.0, 30.0, 20.0]), [30.0; 3]);
        assert_eq!(columns(90.0, vec![10.0, 50.0, 15.0]), [15.0, 55.0, 20.0]);
        assert_eq!(columns(50.0, vec![20.0, 80.0]), [10.0, 40.0]);
    }
}
