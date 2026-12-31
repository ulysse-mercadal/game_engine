//! The look of the editor: colors, fonts, icons, and every control that panels are made
//! of. A panel never picks a color, a radius or a text size by itself.
//!
//! A control can stand for several things at once. When their values differ it gets `None`,
//! and shows that instead of a value.
//!
//! It is a part of `editor_api`, where plugins find it.

mod button;
mod check;
mod choice;
mod color;
mod expression;
mod eyedropper;
mod file;
mod flyout;
mod fold;
mod fonts;
mod icons;
mod key_help;
mod language;
mod list;
mod menu;
mod number;
mod paint;
mod picker;
mod press;
mod property;
mod readings;
mod shortcut_name;
mod state;
mod text;
mod theme;
mod tile;
mod toggles;
mod tool_picker;
mod tree;
mod vector;

pub use button::{
    Button, ButtonKind, TOOL_BUTTON, ToolLine, icon_button, tool_button, tool_toggle,
    tool_with_options,
};
pub use check::{check_box, check_line, check_row};
pub use choice::{ChoiceGroup, choice, grouped_choice, small_choice, tool_choice};
pub use color::{ColorPair, PairChange, color, color_code};
pub use file::{FileField, FileResponse};
pub use flyout::{close_flyout, flyout, flyout_beside, flyout_card, is_flyout_open, show_beside};
pub use fold::{Block, Fold, Header, Heading, header, section, swap_fold, unfold};
pub use fonts::{Typeface, bold, semibold};
pub use icons::{CHEVRON, Icon, LARGE, SMALL};
pub use key_help::{KeyHelp, KeyPart, key_cap};
pub use language::{Language, add_texts, language, set_language, tr, tr_with};
pub use list::{ItemAction, ListAction, ListItems, list_buttons, next_line};
pub use menu::{
    Entry, context_menu, menu, menu_at, menu_at_pointer, menu_that_stays, window_at_pointer,
    window_below, window_in_center,
};
pub use number::{Edited, Number, number};
pub use paint::{Truncated, line_text, line_top, text_width};
pub use press::is_pressed_on;
pub use property::{Property, beside, link_toggle};
pub use readings::{Reading, readings};
pub use shortcut_name::{keypad_text, modifiers_text, shortcut_text};
pub use state::{badge, caption, empty_state, error_details, placeholder};
pub use text::{Written, search, text, text_being_written, write_over};
pub use theme::{Category, DARK, LIGHT, Theme, size, view};
pub use tile::{Tile, icon_tile};
pub use toggles::{axis_toggles, segments};
pub use tool_picker::ToolPicker;
pub use tree::{RowResponse, TreeRow};
pub use vector::vector;

use egui::{Context, Id};

/// Between the values of a summary, see [`Fold::closed`].
pub const SEPARATOR: &str = " · ";

/// In a list or a text that stands for several values at once.
const SEVERAL: &str = "Several";
/// The same, where there is only room for a number.
const SEVERAL_NUMBERS: &str = "—";

/// Prepares a window for the controls. Does nothing the next times.
///
/// # Arguments
///
/// * `ctx` - The window.
pub fn install(ctx: &Context) {
    let id = Id::unique("ui_kit");
    let is_done = ctx.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
    if is_done {
        return;
    }
    ctx.data_mut(|data| data.insert_temp(id, true));
    egui_extras::install_image_loaders(ctx);
    theme::install(ctx);
    Typeface::default().install(ctx);
}
