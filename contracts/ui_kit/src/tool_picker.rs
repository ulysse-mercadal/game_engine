//! The buttons of a toolbar that say what is chosen.

use crate::paint::{focus_ring, line_text, outline, pill, text_width};
use crate::{CHEVRON, Icon, SMALL, Theme, menu_that_stays, semibold, size};
use egui::{Align2, FontId, Id, Popup, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};

/// A button of the toolbar with the name of an option and its value, which opens a menu to change it.
pub struct ToolPicker<'a> {
    pub icon: Option<Icon>,
    /// What the user chooses, in their language.
    pub name: &'a str,
    /// What is chosen now, in their language. Empty for nothing.
    pub value: &'a str,
    /// Whether the option changes what the tools do. Its icon and its value are then green.
    pub is_on: bool,
    /// The tooltip, which says what the choice does.
    pub title: &'a str,
    /// The keys that do the same. Empty for none.
    pub keys: &'a str,
}

impl ToolPicker<'_> {
    const HEIGHT: f32 = 28.0;
    const PADDING: f32 = 8.0;

    /// Draws the button, and its menu while it is open. While the menu of another one is open, the mouse only has to
    /// go over the button, and a click there leaves the new one open.
    ///
    /// # Arguments
    ///
    /// * `ui` - The toolbar.
    /// * `content` - Draws the entries of the menu.
    pub fn show(&self, ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
        let help = match self.keys {
            "" => self.title.to_owned(),
            keys => format!("{} ({keys})", self.title),
        };
        let button = self.button(ui).on_hover_text(help);
        let (ctx, own) = (ui.ctx().clone(), Popup::default_response_id(&button));
        let last = Id::unique("last tool picker");
        let open = ctx.data(|data| data.get_temp::<Id>(last));
        let is_other_open = open.is_some_and(|it| it != own && Popup::is_id_open(&ctx, it));
        let by_mouse = Id::unique("tool picker that the mouse went over");
        if button.hovered() && is_other_open {
            Popup::open_id(&ctx, own);
            ctx.data_mut(|data| data.insert_temp(by_mouse, own));
        }
        menu_that_stays(&button, content);
        let is_open_already = ctx.data(|data| data.get_temp::<Id>(by_mouse)) == Some(own);
        if button.clicked() && is_open_already {
            Popup::open_id(&ctx, own);
            ctx.data_mut(|data| data.remove::<Id>(by_mouse));
        }
        if Popup::is_id_open(&ctx, own) {
            ctx.data_mut(|data| data.insert_temp(last, own));
        }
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
