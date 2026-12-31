use crate::eyedropper::{eyedropper, eyedropper_width};
use crate::number::Edited;
use crate::paint::{field, ink, input, line_text};
use crate::picker::picker;
use crate::property::side_button;
use crate::text::{Written, is_written, write};
use crate::tr;
use crate::{Icon, SEVERAL, Theme, size, tr_with};
use egui::{
    Align2, Color32, FontId, Frame, Popup, PopupCloseBehavior, Pos2, Rect, Role, Sense, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};

/// What the second color and the button to swap take in a [`ColorPair`].
const PAIR_ROOM: f32 = 48.0;

/// A color as the screen shows it. The dot opens a picker, the code can be written, and an
/// eyedropper takes the color of something in the window.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `name` - What has the color.
/// * `value` - The color. `None` if several things differ.
pub fn color(
    ui: &mut Ui,
    name: &str,
    value: impl Into<Option<[u8; 3]>>,
) -> Option<Edited<[u8; 3]>> {
    let value = value.into();
    let space = vec2(ui.available_width(), size::FIELD);
    let (_, area) = ui.allocate_space(space);
    let written = code(ui, name, area, eyedropper_width(), value);
    let taken = eyedropper(ui, name, area).filter(|new| Some(*new) != value);
    let center = pos2(area.left() + 13.0, area.center().y);
    let picked = dot(ui, name, center, value, false);
    picked.or(written.or(taken).map(|value| Edited {
        value,
        gesture: None,
    }))
}

/// Two colors in a single field, with a button to swap them.
pub struct ColorPair<'a> {
    /// What the user reads for each color.
    pub names: [&'a str; 2],
    /// The one of the button.
    pub swap: &'a str,
    pub values: [[u8; 3]; 2],
}

/// What the user did with a [`ColorPair`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PairChange {
    /// Another color, for the one that has this index.
    Color(usize, Edited<[u8; 3]>),
    /// The colors change places. The first one becomes this one before, if the user was still
    /// writing its code when they clicked.
    Swap(Option<[u8; 3]>),
}

impl ColorPair<'_> {
    /// Draws the field. The code is the one of the first color.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    pub fn show(&self, ui: &mut Ui) -> Option<PairChange> {
        let [name, other_name] = self.names;
        let [value, other] = self.values;
        let (_, area) = ui.allocate_space(vec2(ui.available_width(), size::FIELD));
        let written = code(ui, name, area, PAIR_ROOM + eyedropper_width(), Some(value));
        let near = area.with_max_x(area.right() - PAIR_ROOM);
        let taken = eyedropper(ui, name, near).filter(|new| *new != value);
        let middle = area.center().y;
        let first = dot(
            ui,
            name,
            pos2(area.left() + 13.0, middle),
            Some(value),
            false,
        );
        let last = pos2(area.right() - 13.0, middle);
        let second = dot(ui, other_name, last, Some(other), true);
        let center = pos2(area.right() - 37.0, middle);
        let button = Rect::from_center_size(center, Vec2::splat(size::GUTTER));
        let id = ui.scope_id().with(("swap", name));
        if side_button(ui, id, button, Icon::Swap, self.swap, self.swap) {
            return Some(PairChange::Swap(written.or(taken)));
        }
        let changed = written.or(taken).map(|value| Edited {
            value,
            gesture: None,
        });
        let first = first.or(changed).map(|it| PairChange::Color(0, it));
        first.or(second.map(|it| PairChange::Color(1, it)))
    }
}

/// The code of a color, that can be written.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `name` - The one of the color.
/// * `area` - The whole field.
/// * `room` - What is kept at its end for something else.
/// * `value` - The color. `None` for several ones.
fn code(ui: &mut Ui, name: &str, area: Rect, room: f32, value: Option<[u8; 3]>) -> Option<[u8; 3]> {
    let id = ui.scope_id().with(("color", name));
    let text = value.map_or_else(|| tr(SEVERAL).to_owned(), color_code);
    let inside = area
        .with_min_x(area.left() + 28.0)
        .with_max_x(area.right() - room);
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

/// A disc that shows a color and opens a picker.
///
/// The last change may come along with the release of the mouse, so it is still a part
/// of the gesture.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `name` - The one of the color.
/// * `center` - The middle of the disc.
/// * `value` - The color. `None` for several ones.
/// * `has_code` - Whether its code is in the picker, for a color that shows it nowhere else.
fn dot(
    ui: &mut Ui,
    name: &str,
    center: Pos2,
    value: Option<[u8; 3]>,
    has_code: bool,
) -> Option<Edited<[u8; 3]>> {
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
            .show(ui, |ui| {
                let picked = picker(ui, value);
                if !has_code {
                    return picked;
                }
                let width = ui.min_rect().width();
                let (_, area) = ui.allocate_space(vec2(width, size::FIELD));
                picked.or(code(ui, name, area, 0.0, value))
            })
            .inner
    });
    let picked = popup.and_then(|popup| popup.inner);
    let is_held = ui.input(|input| input.pointer.any_down() || input.pointer.any_released());
    picked.map(|value| Edited {
        value,
        gesture: is_held.then_some(id),
    })
}

/// How the user reads and writes a color, such as `#FFC586`.
///
/// # Arguments
///
/// * `color` - Red, green and blue.
pub fn color_code(color: [u8; 3]) -> String {
    let [red, green, blue] = color;
    format!("#{red:02X}{green:02X}{blue:02X}")
}

/// Reads `#FFC586`, with or without the `#`.
///
/// # Arguments
///
/// * `text` - What the user wrote.
fn parse(text: &str) -> Option<[u8; 3]> {
    let digits = text.trim().trim_start_matches('#');
    let is_code = digits.len() == 6 && digits.bytes().all(|it| it.is_ascii_hexdigit());
    let color = u32::from_str_radix(digits, 16).ok().filter(|_| is_code)?;
    let [_, red, green, blue] = color.to_be_bytes();
    Some([red, green, blue])
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::Role as NodeRole;
    use egui::{Context, Event, Modifiers, PointerButton, RawInput};

    const WINDOW: Rect = Rect::from_min_max(Pos2::ZERO, pos2(800.0, 600.0));

    /// Two colors in a field, and a color that differs between several things, in a window.
    struct Canvas {
        ctx: Context,
        values: [[u8; 3]; 2],
        /// The fields of the pair and of the other color.
        areas: [Rect; 2],
        /// The last color given to the several things, that keep theirs.
        chosen: Option<[u8; 3]>,
        /// Where the square of the picker is, while it is open.
        square: Option<Pos2>,
    }

    impl Canvas {
        fn new() -> Self {
            let ctx = Context::default();
            crate::install(&ctx);
            ctx.enable_accesskit();
            let mut canvas = Self {
                ctx,
                values: [[1, 2, 3], [4, 5, 6]],
                areas: [Rect::NOTHING; 2],
                chosen: None,
                square: None,
            };
            canvas.frame(Vec::new());
            canvas
        }

        /// Draws the fields, and applies what they give.
        ///
        /// # Arguments
        ///
        /// * `events` - What the user does.
        fn frame(&mut self, events: Vec<Event>) {
            let input = RawInput {
                screen_rect: Some(WINDOW),
                events,
                ..RawInput::default()
            };
            let ctx = self.ctx.clone();
            let mut output = ctx.run_ui(input, |ui| {
                let space = vec2(ui.available_width(), size::FIELD);
                self.areas[0] = Rect::from_min_size(ui.cursor().min, space);
                self.draw_pair(ui);
                self.areas[1] = Rect::from_min_size(ui.cursor().min, space);
                let edited = color(ui, "Several colors", None);
                self.chosen = edited.map(|it| it.value).or(self.chosen);
            });
            output.textures_delta.clear();
            let update = output.platform_output.accesskit_update;
            let nodes = update.into_iter().flat_map(|update| update.nodes);
            let mut sliders = nodes.filter(|(_, node)| {
                node.role() == NodeRole::Slider && node.label() != Some(tr("Hue"))
            });
            let bounds = sliders.next().and_then(|(_, node)| node.bounds());
            self.square = bounds.map(|it| pos2(it.x0 as f32, it.y0 as f32));
        }

        /// Draws the pair, and applies what it gives as a panel does.
        ///
        /// # Arguments
        ///
        /// * `ui` - Where to draw.
        fn draw_pair(&mut self, ui: &mut Ui) {
            let pair = ColorPair {
                names: ["First", "Second"],
                swap: "Swap",
                values: self.values,
            };
            match pair.show(ui) {
                Some(PairChange::Color(index, edited)) => self.values[index] = edited.value,
                Some(PairChange::Swap(written)) => {
                    self.values[0] = written.unwrap_or(self.values[0]);
                    self.values.reverse();
                }
                None => {}
            }
        }

        /// Presses the mouse somewhere, then releases it.
        ///
        /// # Arguments
        ///
        /// * `pos` - The place.
        fn click(&mut self, pos: Pos2) {
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![button(true)]);
            self.frame(vec![button(false)]);
            self.frame(Vec::new());
        }
    }

    #[test]
    fn only_complete_codes_are_colors() {
        assert_eq!(parse("#FFC586"), Some([255, 197, 134]));
        assert_eq!(parse(" 00ff10 "), Some([0, 255, 16]));
        for text in ["", "#FFF", "+12345", "#GG0000", "é1234"] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_swap_keeps_the_code_that_was_being_written() {
        let mut canvas = Canvas::new();
        let area = canvas.areas[0];
        canvas.click(area.left_center() + vec2(60.0, 0.0));
        canvas.frame(vec![Event::Text("#FF0000".to_owned())]);
        canvas.click(area.right_center() - vec2(37.0, 0.0));
        assert_eq!(canvas.values, [[4, 5, 6], [255, 0, 0]]);
        canvas.click(area.right_center() - vec2(37.0, 0.0));
        assert_eq!(canvas.values, [[255, 0, 0], [4, 5, 6]]);
    }

    #[test]
    fn several_colors_can_all_become_white() {
        let mut canvas = Canvas::new();
        canvas.click(canvas.areas[1].left_center() + vec2(13.0, 0.0));
        let corner = canvas.square.expect("the picker is open");
        assert_eq!(canvas.chosen, None);
        canvas.click(corner);
        assert_eq!(canvas.chosen, Some([255; 3]));
    }

    #[test]
    fn a_hue_alone_does_not_turn_several_colors_white() {
        let mut canvas = Canvas::new();
        canvas.click(canvas.areas[1].left_center() + vec2(13.0, 0.0));
        let corner = canvas.square.expect("the picker is open");
        canvas.click(corner + vec2(100.0, 215.0));
        assert!(canvas.square.is_some());
        assert_eq!(canvas.chosen, None);
    }
}
