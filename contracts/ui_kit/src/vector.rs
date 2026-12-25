use crate::number::{Edited, Letter, Number, show};
use crate::paint::pill;
use crate::{Theme, size};
use egui::{Rect, Ui, pos2, vec2};

/// After the last number.
const MARGIN: f32 = 7.0;

const LETTERS: [&str; 4] = ["X", "Y", "Z", "W"];

/// Numbers that go together, in a single field. Returns which one changed.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `name` - What the numbers are.
/// * `values` - The numbers. `None` where several things differ.
/// * `options` - How to show them.
pub fn vector(
    ui: &mut Ui,
    name: &str,
    values: &[Option<f64>],
    options: &Number,
) -> Option<(usize, Edited<f64>)> {
    let theme = Theme::of(ui);
    let space = vec2(ui.available_width(), size::FIELD);
    let (_, area) = ui.allocate_space(space);
    let fill = match ui.is_enabled() {
        true => theme.field,
        false => theme.disabled_fill,
    };
    pill(ui, area, fill);
    let width = (area.width() - MARGIN) / values.len().max(1) as f32;
    let mut result = None;
    for (index, value) in values.iter().enumerate() {
        let left = area.left() + width * index as f32;
        let part = Rect::from_min_size(pos2(left, area.top()), vec2(width, area.height()));
        let text = LETTERS.get(index).copied().unwrap_or_default();
        let color = theme.axes.get(index).copied().unwrap_or(theme.secondary);
        let letter = Letter { text, color };
        let id = ui.scope_id().with(("vector", name, index));
        let label = format!("{name} {text}");
        let edited = show(ui, id, part, &label, *value, options, Some(letter));
        result = result.or(edited.map(|edited| (index, edited)));
    }
    result
}
