use crate::paint::{focus_ring, line_text, pill, text_width};
use crate::{CHEVRON, Icon, LARGE, SMALL, Theme, fonts, size, tr_with, window_below};
use egui::{
    Align2, Color32, FontId, Rect, Response, RichText, Role, Sense, Ui, Vec2, WidgetInfo, pos2,
    vec2,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonKind {
    /// At most one in a panel.
    Main,
    #[default]
    Normal,
    /// Without a background.
    Quiet,
    /// For what destroys something.
    Risky,
}

/// A button with a text.
pub struct Button<'a> {
    label: &'a str,
    icon: Option<Icon>,
    keys: &'a str,
    kind: ButtonKind,
    fills_width: bool,
    height: f32,
    padding: f32,
}

const ICON_SPACE: f32 = SMALL + 5.0;

impl<'a> Button<'a> {
    /// How the keys are written.
    const KEYS: FontId = FontId::proportional(11.0);

    /// A button of the usual size.
    ///
    /// # Arguments
    ///
    /// * `label` - What is written on it.
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            icon: None,
            keys: "",
            kind: ButtonKind::Normal,
            fills_width: false,
            height: size::FIELD,
            padding: 14.0,
        }
    }

    /// Adds an icon before the label.
    ///
    /// # Arguments
    ///
    /// * `icon` - The icon.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Adds its keys after the label.
    ///
    /// # Arguments
    ///
    /// * `keys` - The name of the keys.
    pub fn keys(mut self, keys: &'a str) -> Self {
        self.keys = keys;
        self
    }

    /// Changes how the button looks.
    ///
    /// # Arguments
    ///
    /// * `kind` - What the button is for.
    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    /// As wide as what it is in.
    pub fn wide(mut self) -> Self {
        self.fills_width = true;
        self
    }

    /// For the most important one of the window.
    pub fn large(mut self) -> Self {
        self.height = size::LARGE_BUTTON;
        self.padding = 20.0;
        self
    }

    /// How wide the button is, unless it fills what it is in.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it will be drawn.
    pub fn width(&self, ui: &Ui) -> f32 {
        self.content_width(ui) + 2.0 * self.padding
    }

    /// How wide the icon, the label and the keys are together.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where they will be drawn.
    fn content_width(&self, ui: &Ui) -> f32 {
        let icon = if self.icon.is_some() { ICON_SPACE } else { 0.0 };
        icon + text_width(ui, self.label, self.font()) + self.keys_width(ui)
    }

    /// How wide the keys are, with what is between the label and them.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where they will be drawn.
    fn keys_width(&self, ui: &Ui) -> f32 {
        match self.keys {
            "" => 0.0,
            keys => size::GAP + text_width(ui, keys, Self::KEYS),
        }
    }

    fn font(&self) -> FontId {
        match self.kind {
            ButtonKind::Main => fonts::bold(12.0),
            _ => fonts::semibold(12.0),
        }
    }

    /// Draws the button.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    pub fn show(self, ui: &mut Ui) -> Response {
        let content = self.content_width(ui);
        let width = match self.fills_width {
            true => ui.available_width(),
            false => self.width(ui),
        };
        let (area, response) = ui.allocate_exact_size(vec2(width, self.height), Sense::click());
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, self.label));
        let (fill, ink) = self.colors(ui, &response);
        pill(ui, area, fill);
        focus_ring(ui, area, &response);
        if let Some(icon) = self.icon.filter(|_| area.width() < content) {
            icon.paint(ui, area.center(), SMALL, ink);
            return response;
        }
        let mut inside = Rect::from_center_size(area.center(), vec2(content, area.height()));
        if let Some(icon) = self.icon {
            let center = pos2(inside.left() + SMALL / 2.0, inside.center().y);
            icon.paint(ui, center, SMALL, ink);
            inside.min.x += ICON_SPACE;
        }
        let keys = Rect::from_x_y_ranges(
            inside.right() - self.keys_width(ui)..=inside.right(),
            inside.y_range(),
        );
        if !self.keys.is_empty() {
            let faint = Theme::of(ui).muted;
            line_text(ui, keys, self.keys, Self::KEYS, faint, Align2::RIGHT_CENTER);
        }
        inside.max.x = match self.keys {
            "" => inside.max.x.max(area.right() - self.padding),
            _ => keys.left(),
        };
        line_text(
            ui,
            inside,
            self.label,
            self.font(),
            ink,
            Align2::LEFT_CENTER,
        );
        response
    }

    /// The colors of the shape and of what is on it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the button is drawn.
    /// * `response` - What the user does with the button.
    fn colors(&self, ui: &Ui, response: &Response) -> (Color32, Color32) {
        let theme = Theme::of(ui);
        if !ui.is_enabled() {
            let fill = match self.kind {
                ButtonKind::Quiet => Color32::TRANSPARENT,
                _ => theme.disabled_fill,
            };
            return (fill, theme.disabled);
        }
        let [rest, hovered, pressed] = match self.kind {
            ButtonKind::Main => [theme.green, theme.green_hover, theme.green_pressed],
            ButtonKind::Normal => [theme.button, theme.hover, theme.thin_line],
            ButtonKind::Quiet => [Color32::TRANSPARENT, theme.button, theme.thin_line],
            ButtonKind::Risky => [
                theme.error_fill,
                theme.error_fill_hover,
                theme.error_fill_hover,
            ],
        };
        let fill = if response.is_pointer_button_down_on() {
            pressed
        } else if response.hovered() {
            hovered
        } else {
            rest
        };
        let ink = match self.kind {
            ButtonKind::Main => theme.on_green,
            ButtonKind::Normal => theme.text,
            ButtonKind::Quiet if response.hovered() => theme.text,
            ButtonKind::Quiet => theme.secondary,
            ButtonKind::Risky => theme.on_error_fill,
        };
        (fill, ink)
    }
}

/// A button with only an icon. Its name is in a tooltip.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `icon` - The icon.
/// * `name` - What the button does, for the tooltip.
pub fn icon_button(ui: &mut Ui, icon: Icon, name: &str) -> Response {
    let theme = Theme::of(ui);
    let (area, response) = ui.allocate_exact_size(Vec2::splat(size::ROW), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    let ink = if !enabled {
        theme.disabled
    } else if response.is_pointer_button_down_on() {
        pill(ui, area, theme.thin_line);
        theme.text
    } else if response.hovered() {
        pill(ui, area, theme.button);
        theme.text
    } else {
        theme.secondary
    };
    icon.paint(ui, area.center(), SMALL, ink);
    focus_ring(ui, area, &response);
    response.on_hover_text(name)
}

/// A button of the toolbar that stays pressed. It has no tooltip of its own.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `icon` - The icon.
/// * `name` - What the button does, for screen readers.
/// * `is_on` - Whether it is pressed.
pub fn tool_toggle(ui: &mut Ui, icon: Icon, name: &str, is_on: bool) -> Response {
    let theme = Theme::of(ui);
    let (area, response) = ui.allocate_exact_size(vec2(36.0, 28.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_on, name));
    let ink = if is_on {
        pill(ui, area, theme.selection);
        theme.on_selection
    } else if response.hovered() {
        pill(ui, area, theme.button);
        theme.text
    } else {
        theme.text
    };
    icon.paint(ui, area.center(), LARGE, ink);
    focus_ring(ui, area, &response);
    response
}

/// A tool of a list, with its icon and its name, that stays pressed while the user holds it. It has no
/// tooltip of its own.
pub struct ToolLine<'a> {
    icon: Icon,
    name: &'a str,
    keys: &'a str,
    is_on: bool,
    opens: bool,
    role: Role,
}

impl<'a> ToolLine<'a> {
    const PADDING: f32 = 9.0;
    /// A line that is not as wide only shows the icon.
    const NARROW: f32 = 60.0;

    /// A line for a tool that the user does not hold.
    ///
    /// # Arguments
    ///
    /// * `icon` - The icon.
    /// * `name` - What the tool is called, in the language of the user.
    pub fn new(icon: Icon, name: &'a str) -> Self {
        Self {
            icon,
            name,
            keys: "",
            is_on: false,
            opens: false,
            role: Role::Button,
        }
    }

    /// Fills the line with green while the user holds the tool.
    ///
    /// # Arguments
    ///
    /// * `is_on` - Whether they hold it.
    pub fn on(mut self, is_on: bool) -> Self {
        self.is_on = is_on;
        self
    }

    /// Writes the keys that take the tool, at the end of the line.
    ///
    /// # Arguments
    ///
    /// * `keys` - Their names. Empty for none.
    pub fn keys(mut self, keys: &'a str) -> Self {
        self.keys = keys;
        self
    }

    /// Shows a small arrow at the end of the line, for one that has others behind it.
    ///
    /// # Arguments
    ///
    /// * `opens` - Whether there are others.
    pub fn opens(mut self, opens: bool) -> Self {
        self.opens = opens;
        if opens {
            self.role = Role::ComboBox;
        }
        self
    }

    /// Makes it one of several choices where a single one counts at a time, for those who do not see the screen.
    pub fn exclusive(mut self) -> Self {
        self.role = Role::RadioButton;
        self
    }

    /// The least width that shows the whole line.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it will be drawn.
    pub fn width(&self, ui: &Ui) -> f32 {
        let name = text_width(ui, self.name, fonts::semibold(12.0));
        let keys = match self.keys {
            "" => 0.0,
            keys => text_width(ui, keys, FontId::monospace(11.0)) + size::GAP,
        };
        let arrow = if self.opens { CHEVRON } else { 0.0 };
        (2.0 * Self::PADDING + ICON_SPACE + 3.0 + name + keys + arrow).ceil()
    }

    /// Draws the line.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `width` - The width of the line.
    pub fn show(self, ui: &mut Ui, width: f32) -> Response {
        let theme = Theme::of(ui);
        let (area, response) = ui.allocate_exact_size(vec2(width, size::FIELD), Sense::click());
        response.widget_info(|| {
            WidgetInfo::selected(self.role, ui.is_enabled(), self.is_on, self.name)
        });
        let (fill, ink, faint) = match (self.is_on, response.hovered()) {
            (true, false) => (theme.green, theme.on_green, theme.on_green),
            (true, true) => (theme.green_hover, theme.on_green, theme.on_green),
            (false, true) => (theme.button, theme.text, theme.muted),
            (false, false) => (Color32::TRANSPARENT, theme.text, theme.muted),
        };
        let (ink, faint) = match ui.is_enabled() {
            true => (ink, faint),
            false => (theme.disabled, theme.disabled),
        };
        pill(ui, area, fill);
        if width < Self::NARROW {
            self.icon.paint(ui, area.center(), SMALL, ink);
            if self.opens {
                let corner = area.right_bottom() - vec2(6.0, 6.0);
                Icon::ChevronRight.paint(ui, corner, CHEVRON * 0.75, faint);
            }
            focus_ring(ui, area, &response);
            return response;
        }
        let inside = area.shrink2(vec2(Self::PADDING, 0.0));
        let center = pos2(inside.left() + SMALL / 2.0, inside.center().y);
        self.icon.paint(ui, center, SMALL, ink);
        let keys = FontId::monospace(11.0);
        let mut label = inside.with_min_x(inside.left() + ICON_SPACE + 3.0);
        if self.opens {
            let center = pos2(inside.right() - 4.0, inside.center().y);
            Icon::ChevronRight.paint(ui, center, CHEVRON, faint);
            label.max.x -= CHEVRON;
        } else if !self.keys.is_empty() {
            label.max.x -= text_width(ui, self.keys, keys.clone()) + size::GAP;
            line_text(ui, inside, self.keys, keys, faint, Align2::RIGHT_CENTER);
        }
        let font = match self.is_on {
            true => fonts::semibold(12.0),
            false => FontId::proportional(12.0),
        };
        line_text(ui, label, self.name, font, ink, Align2::LEFT_CENTER);
        focus_ring(ui, area, &response);
        response
    }
}

/// Size of a [`tool_button`].
pub const TOOL_BUTTON: Vec2 = vec2(30.0, 28.0);

/// A button of the toolbar with only an icon, which is larger there. It has no tooltip
/// of its own.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `icon` - The icon.
/// * `name` - What the button does, for screen readers.
/// * `is_enabled` - Whether it can be used now.
pub fn tool_button(ui: &mut Ui, icon: Icon, name: &str, is_enabled: bool) -> Response {
    let theme = Theme::of(ui);
    let sense = if is_enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (area, response) = ui.allocate_exact_size(TOOL_BUTTON, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, is_enabled, name));
    if is_enabled && response.hovered() {
        pill(ui, area, theme.button);
    }
    let ink = if is_enabled {
        theme.text
    } else {
        theme.disabled
    };
    icon.paint(ui, area.center(), LARGE, ink);
    focus_ring(ui, area, &response);
    response
}

/// A button of the toolbar that stays pressed, with an arrow that opens a window with its options. Returns
/// whether the button was clicked.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `icon` - The icon.
/// * `name` - What the button turns on, which is also the title of the window.
/// * `help` - The tooltip of the button.
/// * `is_on` - Whether it is pressed.
/// * `options` - What is in the window.
pub fn tool_with_options(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    help: &str,
    is_on: bool,
    options: impl FnOnce(&mut Ui),
) -> bool {
    const WIDTH: f32 = 280.0;
    let button = tool_toggle(ui, icon, name, is_on).on_hover_text(help);
    let theme = Theme::of(ui);
    let (area, arrow) = ui.allocate_exact_size(vec2(16.0, 28.0), Sense::click());
    let label = tr_with("Options of {title}", &[("title", &name)]);
    arrow.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
    if arrow.hovered() {
        pill(ui, area, theme.button);
    }
    Icon::ChevronDown.paint(ui, area.center(), CHEVRON, theme.secondary);
    focus_ring(ui, area, &arrow);
    window_below(&arrow.on_hover_text(label), |ui| {
        ui.set_width(WIDTH);
        ui.label(
            RichText::new(name)
                .font(fonts::semibold(13.0))
                .color(theme.text),
        );
        options(ui);
    });
    button.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput};

    #[test]
    fn a_large_button_is_taller() {
        let ctx = Context::default();
        crate::install(&ctx);
        let mut heights = Vec::new();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let buttons = [Button::new("Play"), Button::new("Play").large()];
            heights = buttons.map(|it| it.show(ui).rect.height()).to_vec();
        });
        output.textures_delta.clear();
        assert_eq!(heights, [size::FIELD, size::LARGE_BUTTON]);
    }
}
