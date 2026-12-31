//! The buttons of a toolbar that say what is chosen, and the choices with a picture that they open.

use crate::drawing::{DRAWING, Drawing};
use crate::key_help::key_cap;
use crate::paint::{focus_ring, line_text, outline, pill, text_width};
use crate::{CHEVRON, Icon, SMALL, Theme, semibold, size, window_below};
use egui::{
    Align2, Color32, FontId, Popup, Rect, Response, RichText, Role, Sense, Stroke, Ui, WidgetInfo,
    pos2, vec2,
};

/// A button of the toolbar with the name of an option and its value, which opens a window to change it.
pub struct ToolPicker<'a> {
    pub icon: Option<Icon>,
    /// What the user chooses, in their language.
    pub name: &'a str,
    /// What is chosen now, in their language. Empty for an option that is off.
    pub value: &'a str,
    /// Whether the option changes what the tools do. Its icon and its value are then green.
    pub is_on: bool,
    /// The title of the window, which is also the tooltip.
    pub title: &'a str,
    /// The keys that do the same. Empty for none.
    pub keys: &'a str,
}

impl ToolPicker<'_> {
    const HEIGHT: f32 = 28.0;
    const PADDING: f32 = 8.0;
    const WINDOW: f32 = 270.0;

    /// Draws the button, and its window while it is open.
    ///
    /// # Arguments
    ///
    /// * `ui` - The toolbar.
    /// * `content` - What is in the window, below its title.
    pub fn show(&self, ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
        let help = match self.keys {
            "" => self.title.to_owned(),
            keys => format!("{} ({keys})", self.title),
        };
        let button = self.button(ui).on_hover_text(help);
        window_below(&button, |ui| {
            ui.set_width(Self::WINDOW);
            ui.spacing_mut().item_spacing.y = 2.0;
            let color = Theme::of(ui).text;
            ui.horizontal(|ui| {
                let title = RichText::new(self.title).font(semibold(13.0));
                ui.label(title.color(color));
                key_cap(ui, self.keys);
            });
            ui.add_space(size::GAP);
            content(ui);
        });
    }

    /// Draws the button.
    ///
    /// # Arguments
    ///
    /// * `ui` - The toolbar.
    fn button(&self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let (thin, strong) = (FontId::proportional(12.0), semibold(12.0));
        let icon = self.icon.map_or(0.0, |_| SMALL + size::GAP);
        let name = text_width(ui, self.name, thin.clone()) + size::GAP;
        let value = match self.value {
            "" => 0.0,
            value => text_width(ui, value, strong.clone()) + size::GAP,
        };
        let width = 2.0 * Self::PADDING + icon + name + value + CHEVRON;
        let space = vec2(width.ceil(), Self::HEIGHT);
        let (area, response) = ui.allocate_exact_size(space, Sense::click());
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::ComboBox, true, self.name);
            info.current_text_value = Some(self.value.to_owned());
            info
        });
        let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
        if is_open || response.hovered() {
            pill(ui, area, theme.button);
        }
        if is_open {
            outline(ui, area, (1.0, theme.green_text));
        }
        let ink = match self.is_on {
            true => theme.green_text,
            false => theme.text,
        };
        let mut inside = area.shrink2(vec2(Self::PADDING, 0.0));
        if let Some(shown) = self.icon {
            let center = pos2(inside.left() + SMALL / 2.0, inside.center().y);
            shown.paint(ui, center, SMALL, ink);
        }
        inside.min.x += icon;
        line_text(
            ui,
            inside,
            self.name,
            thin,
            theme.muted,
            Align2::LEFT_CENTER,
        );
        inside.min.x += name;
        line_text(ui, inside, self.value, strong, ink, Align2::LEFT_CENTER);
        let end = pos2(inside.right() - CHEVRON / 2.0, inside.center().y);
        Icon::ChevronDown.paint(ui, end, CHEVRON, theme.secondary);
        focus_ring(ui, area, &response);
        response
    }
}

/// What a [`picture_choice`] shows at its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceMark {
    /// A check mark once it is chosen: there is a single choice.
    Only,
    /// A box to check: there can be several choices.
    OneOfSeveral,
}

/// A line of a window with a small picture and a name, to choose between things that are easier to see than to read.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `name` - The name, in the language of the user.
/// * `help` - The tooltip. Empty for none.
/// * `is_chosen` - Whether it is chosen.
/// * `mark` - Whether others can be chosen too.
/// * `picture` - Draws the picture.
pub fn picture_choice(
    ui: &mut Ui,
    name: &str,
    help: &str,
    is_chosen: bool,
    mark: ChoiceMark,
    picture: impl FnOnce(&Drawing),
) -> Response {
    const MARGIN: f32 = 4.0;
    const RADIUS: f32 = 10.0;
    const BOX: f32 = 8.0;
    let theme = Theme::of(ui);
    let space = vec2(ui.available_width(), DRAWING + 2.0 * MARGIN);
    let (area, response) = ui.allocate_exact_size(space, Sense::click());
    let role = match mark {
        ChoiceMark::Only => Role::RadioButton,
        ChoiceMark::OneOfSeveral => Role::CheckBox,
    };
    response.widget_info(|| WidgetInfo::selected(role, true, is_chosen, name));
    let fill = match (is_chosen, response.hovered()) {
        (_, true) => theme.hover,
        (true, false) => theme.button,
        (false, false) => Color32::TRANSPARENT,
    };
    ui.painter().rect_filled(area, RADIUS, fill);
    let start = area.min + vec2(MARGIN, MARGIN);
    let square = Rect::from_min_size(start, vec2(DRAWING, DRAWING));
    picture(&Drawing::new(ui, square));
    let label = area.with_min_x(square.right() + 2.0 * MARGIN);
    let font = semibold(12.0);
    line_text(ui, label, name, font, theme.text, Align2::LEFT_CENTER);
    let end = area.right_center() - vec2(BOX + 2.0 * MARGIN, 0.0);
    match (mark, is_chosen) {
        (ChoiceMark::Only, true) => Icon::Check.paint(ui, end, SMALL, theme.green_text),
        (ChoiceMark::OneOfSeveral, true) => {
            ui.painter().circle_filled(end, BOX, theme.green);
            Icon::Check.paint(ui, end, CHEVRON, theme.on_green);
        }
        (ChoiceMark::OneOfSeveral, false) => {
            let line = Stroke::new(1.0, theme.outline);
            ui.painter().circle_stroke(end, BOX - 0.5, line);
        }
        (ChoiceMark::Only, false) => {}
    }
    focus_ring(ui, area, &response);
    match help {
        "" => response,
        help => response.on_hover_text(help),
    }
}
