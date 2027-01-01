use crate::fonts;
use egui::epaint::{CornerRadius, Shadow};
use egui::{Color32, Context, FontId, Margin, Stroke, Style, TextStyle, Ui, Visuals, vec2};

/// The colors of the editor. No color is written anywhere else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub is_dark: bool,
    /// Between panels, and the menu bar.
    pub background: Color32,
    /// Surface of a panel, and the toolbar.
    pub panel: Color32,
    /// Title of a component.
    pub header: Color32,
    /// Menus and tooltips.
    pub menu: Color32,
    /// Field at rest.
    pub field: Color32,
    pub field_hover: Color32,
    /// Button at rest, and the active tab.
    pub button: Color32,
    /// Button or menu entry under the mouse.
    pub hover: Color32,
    /// Separators, and the outline of menus.
    pub line: Color32,
    /// Row under the mouse, and the line between rows.
    pub thin_line: Color32,
    /// Outline of a field under the mouse, or of an empty check box.
    pub outline: Color32,
    pub text: Color32,
    /// Labels, and icons that stay discreet.
    pub secondary: Color32,
    /// Units and help.
    pub muted: Color32,
    pub disabled: Color32,
    /// Green for text and outlines: selection, input, focus.
    pub green_text: Color32,
    /// Green to fill: main button, checked box. Text on it is `on_green`.
    pub green: Color32,
    pub green_hover: Color32,
    pub green_pressed: Color32,
    pub on_green: Color32,
    /// Selected row or tool.
    pub selection: Color32,
    pub on_selection: Color32,
    /// Field that accepts what is being dragged.
    pub drop: Color32,
    /// Behind selected text.
    pub text_selection: Color32,
    pub on_text_selection: Color32,
    /// Field being edited.
    pub input: Color32,
    /// Filled part of a number that has limits.
    pub gauge: Color32,
    pub error: Color32,
    pub error_fill: Color32,
    pub on_error_fill: Color32,
    pub error_fill_hover: Color32,
    pub warning: Color32,
    pub warning_fill: Color32,
    /// Field or button that is disabled.
    pub disabled_fill: Color32,
    /// Letters X, Y and Z.
    pub axes: [Color32; 3],
    pub shadow: Color32,
    /// See [`Category`].
    categories: [Color32; 6],
}

/// Tells things of several kinds apart, such as the blocks of a script. Plugins choose what
/// each one is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Yellow,
    Orange,
    Blue,
    Green,
    Cyan,
    Purple,
}

pub const DARK: Theme = Theme {
    is_dark: true,
    background: rgb(0x000000),
    panel: rgb(0x121212),
    header: rgb(0x1C1C1C),
    menu: rgb(0x282828),
    field: rgb(0x222222),
    field_hover: rgb(0x2C2C2C),
    button: rgb(0x2A2A2A),
    hover: rgb(0x3B3B3B),
    line: rgb(0x333333),
    thin_line: rgb(0x1F1F1F),
    outline: rgb(0x6E6E6E),
    text: rgb(0xF2F2F2),
    secondary: rgb(0xB3B3B3),
    muted: rgb(0x9A9A9A),
    disabled: rgb(0x6F6F6F),
    green_text: rgb(0x2BD96A),
    green: rgb(0x2BD96A),
    green_hover: rgb(0x5FE991),
    green_pressed: rgb(0x1FAE54),
    on_green: rgb(0x04170A),
    selection: rgb(0x2A2A2A),
    on_selection: rgb(0x2BD96A),
    drop: rgb(0x14371F),
    text_selection: rgb(0x1C7A41),
    on_text_selection: rgb(0xFFFFFF),
    input: rgb(0x000000),
    gauge: rgb(0x454545),
    error: rgb(0xFF7B72),
    error_fill: rgb(0x3D1A1A),
    on_error_fill: rgb(0xFFC9C4),
    error_fill_hover: rgb(0x552424),
    warning: rgb(0xF5C042),
    warning_fill: rgb(0x3A2E0E),
    disabled_fill: rgb(0x191919),
    axes: [rgb(0xFF6B76), rgb(0xD4D84A), rgb(0x6EA4FF)],
    shadow: Color32::from_black_alpha(140),
    categories: [
        rgb(0x5C4910),
        rgb(0x6B3A17),
        rgb(0x1F4273),
        rgb(0x1B5435),
        rgb(0x14545C),
        rgb(0x4B2F70),
    ],
};

pub const LIGHT: Theme = Theme {
    is_dark: false,
    background: rgb(0xE9E9E9),
    panel: rgb(0xFFFFFF),
    header: rgb(0xF4F4F4),
    menu: rgb(0xFFFFFF),
    field: rgb(0xF1F1F1),
    field_hover: rgb(0xE8E8E8),
    button: rgb(0xE8E8E8),
    hover: rgb(0xD9D9D9),
    line: rgb(0xDCDCDC),
    thin_line: rgb(0xEEEEEE),
    outline: rgb(0x9A9A9A),
    text: rgb(0x121212),
    secondary: rgb(0x4F4F4F),
    muted: rgb(0x666666),
    disabled: rgb(0x9B9B9B),
    green_text: rgb(0x0F7A3C),
    green: rgb(0x2BD96A),
    green_hover: rgb(0x4BE483),
    green_pressed: rgb(0x1FAE54),
    on_green: rgb(0x04170A),
    selection: rgb(0xE2F5E9),
    on_selection: rgb(0x0F7A3C),
    drop: rgb(0xD5F3E0),
    text_selection: rgb(0xBDECCD),
    on_text_selection: rgb(0x0A2E18),
    input: rgb(0xFFFFFF),
    gauge: rgb(0xCFCFCF),
    error: rgb(0xB3261E),
    error_fill: rgb(0xFBE4E2),
    on_error_fill: rgb(0x8C1D18),
    error_fill_hover: rgb(0xF5CFCB),
    warning: rgb(0x8A5A00),
    warning_fill: rgb(0xFBEECB),
    disabled_fill: rgb(0xF7F7F7),
    axes: [rgb(0xC2293A), rgb(0x6A6D00), rgb(0x2459CF)],
    shadow: Color32::from_black_alpha(46),
    categories: [
        rgb(0xF6E2A3),
        rgb(0xFAD5BA),
        rgb(0xC6DCF9),
        rgb(0xC3EAD1),
        rgb(0xBFE8EC),
        rgb(0xE1D1F6),
    ],
};

/// A color from its code.
///
/// # Arguments
///
/// * `color` - The code, such as `0xffc586`.
const fn rgb(color: u32) -> Color32 {
    let [_, red, green, blue] = color.to_be_bytes();
    Color32::from_rgb(red, green, blue)
}

/// Colors of what is drawn over the image of the scene. It looks the same with both
/// themes.
pub mod view {
    use super::{Color32, rgb};

    pub const SELECTION: Color32 = rgb(0x2BD96A);
    /// X, Y and Z. Y is yellow, or it would look selected.
    pub const AXES: [Color32; 3] = [rgb(0xFF6B76), rgb(0xD4D84A), rgb(0x6EA4FF)];
    pub const ON_AXIS: Color32 = rgb(0x121212);
    /// Over the last image, when the next one could not be drawn.
    pub const VEIL: Color32 = Color32::from_black_alpha(184);
}

/// Sizes in points.
pub mod size {
    pub const FIELD: f32 = 26.0;
    pub const LARGE_BUTTON: f32 = 30.0;
    pub const SEARCH: f32 = 28.0;
    pub const ROW: f32 = 24.0;
    pub const TAB_BAR: f32 = 36.0;
    pub const HEADER: f32 = 32.0;
    pub const MENU_BAR: f32 = 32.0;
    pub const TOOLBAR: f32 = 44.0;
    pub const FOOTER: f32 = 30.0;
    pub const MENU_ENTRY: f32 = 28.0;
    pub const CHECK_BOX: f32 = 16.0;
    pub const GAP: f32 = 6.0;
    pub const INDENT: f32 = 12.0;
    pub const LABEL: f32 = 80.0;
    /// Right of a field, for the arrow that resets it.
    pub const GUTTER: f32 = 18.0;
    pub const PANEL_MIN: f32 = 250.0;
    /// A column that only has icons.
    pub const NARROW_PANEL: f32 = 48.0;
    pub const PANEL_RADIUS: u8 = 8;
    pub const MENU_RADIUS: u8 = 19;
}

impl Theme {
    /// The theme in use.
    ///
    /// # Arguments
    ///
    /// * `ui` - What is drawn with it.
    pub fn of(ui: &Ui) -> &'static Self {
        Self::get(ui.visuals().dark_mode)
    }

    /// The dark theme, or the light one.
    ///
    /// # Arguments
    ///
    /// * `is_dark` - Whether to give the dark one.
    pub fn get(is_dark: bool) -> &'static Self {
        if is_dark { &DARK } else { &LIGHT }
    }

    /// The color behind what is of a category. The main text can be read on it.
    ///
    /// # Arguments
    ///
    /// * `category` - The category.
    pub fn category(&self, category: Category) -> Color32 {
        self.categories[category as usize]
    }

    /// Around the widget that has the keyboard.
    pub fn focus(&self) -> Stroke {
        Stroke::new(2.0, self.green_text)
    }

    /// For what egui draws by itself: menus, tooltips, scroll bars.
    fn style(&self) -> Style {
        let mut style = Style {
            visuals: self.visuals(),
            ..Style::default()
        };
        let spacing = &mut style.spacing;
        spacing.item_spacing = vec2(size::GAP, size::GAP);
        spacing.button_padding = vec2(14.0, 5.0);
        spacing.interact_size.y = size::FIELD;
        spacing.indent = size::INDENT;
        spacing.menu_margin = Margin::same(5);
        style.text_styles = [
            (TextStyle::Heading, fonts::semibold(13.0)),
            (TextStyle::Body, FontId::proportional(12.0)),
            (TextStyle::Button, FontId::proportional(12.0)),
            (TextStyle::Small, FontId::proportional(11.0)),
            (TextStyle::Monospace, FontId::monospace(11.0)),
        ]
        .into();
        style
    }

    /// How egui draws what this library does not.
    ///
    /// The color of a selection is only seen behind text, since rows and tabs are drawn by
    /// this library. Disabled controls are not faded, since they have their own colors.
    /// Controls do not grow under the mouse, since nothing moves there.
    fn visuals(&self) -> Visuals {
        let mut visuals = match self.is_dark {
            true => Visuals::dark(),
            false => Visuals::light(),
        };
        visuals.panel_fill = self.panel;
        visuals.window_fill = self.menu;
        visuals.window_stroke = Stroke::new(1.0, self.line);
        visuals.window_corner_radius = CornerRadius::same(16);
        visuals.menu_corner_radius = CornerRadius::same(size::MENU_RADIUS);
        visuals.popup_shadow = Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: self.shadow,
        };
        visuals.window_shadow = visuals.popup_shadow;
        visuals.extreme_bg_color = self.field;
        visuals.text_edit_bg_color = Some(self.field);
        visuals.faint_bg_color = self.thin_line;
        visuals.warn_fg_color = self.warning;
        visuals.error_fg_color = self.error;
        visuals.hyperlink_color = self.green_text;
        visuals.selection.bg_fill = self.text_selection;
        visuals.selection.stroke = Stroke::new(1.0, self.on_text_selection);
        visuals.disabled_alpha = 1.0;
        let widgets = &mut visuals.widgets;
        for (state, fill, outline) in [
            (&mut widgets.noninteractive, self.panel, self.line),
            (&mut widgets.inactive, self.button, Color32::TRANSPARENT),
            (&mut widgets.hovered, self.hover, Color32::TRANSPARENT),
            (&mut widgets.active, self.thin_line, Color32::TRANSPARENT),
            (&mut widgets.open, self.hover, self.green_text),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, outline);
            state.fg_stroke = Stroke::new(1.0, self.text);
            state.corner_radius = CornerRadius::same(13);
            state.expansion = 0.0;
        }
        visuals
    }
}

/// Gives both themes to egui. `Context::set_theme` then chooses one.
///
/// # Arguments
///
/// * `ctx` - The window.
pub(crate) fn install(ctx: &Context) {
    for (kind, theme) in [(egui::Theme::Dark, &DARK), (egui::Theme::Light, &LIGHT)] {
        ctx.set_style_of(kind, theme.style());
    }
}
