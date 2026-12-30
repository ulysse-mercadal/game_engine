use crate::paint::{line_text, pill, text_width};
use crate::{Icon, SMALL, Theme, semibold, tr};
use egui::{Align2, Color32, FontId, Key, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};

/// How high a key is.
const HEIGHT: f32 = 18.0;

/// What a key does, for the help of a tool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyHelp {
    /// What the user presses. A button of the mouse goes with the Shift or Ctrl before it, and does the same as
    /// another key before it.
    pub keys: &'static [KeyPart],
    /// In a few words, in English.
    pub effect: &'static str,
}

/// Draws the keys of something beside its name, as a single key. Draws nothing without any.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `keys` - What is written on it.
pub fn key_cap(ui: &mut Ui, keys: &str) {
    if keys.is_empty() {
        return;
    }
    let font = semibold(11.0);
    let width = (text_width(ui, keys, font.clone()).ceil() + 12.0).max(HEIGHT);
    let (area, response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, keys));
    let theme = Theme::of(ui);
    pill(ui, area, theme.button);
    line_text(ui, area, keys, font, theme.text, Align2::CENTER_CENTER);
}

/// Something that the user presses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyPart {
    Key(Key),
    Shift,
    Alt,
    /// Ctrl, or Cmd on a Mac.
    Command,
    /// Any digit.
    Digits,
    Wheel,
    LeftButton,
    MiddleButton,
    RightButton,
}

/// A piece of what is drawn for a key.
enum Piece {
    /// The key, with what is written on it.
    Cap(&'static str),
    Word(&'static str),
    /// With its name, unless a word says it.
    Icon(Icon, &'static str),
}

impl KeyHelp {
    /// Where the effects start, from the left of the keys.
    const EFFECT: f32 = 96.0;
    const ROW: f32 = 22.0;

    /// Draws the keys and what they do in a row, among others.
    ///
    /// # Arguments
    ///
    /// * `ui` - The row.
    pub fn show_in_row(&self, ui: &mut Ui) -> Response {
        const GAP: f32 = 4.0;
        const BEFORE_EFFECT: f32 = 4.0;
        let pieces: Vec<_> = self.keys.iter().flat_map(|part| part.short()).collect();
        let effect = tr(self.effect);
        let font = FontId::proportional(12.0);
        let keys: f32 = pieces.iter().map(|piece| piece.width(ui) + GAP).sum();
        let written = text_width(ui, effect, font.clone()).ceil();
        let size = vec2(keys + BEFORE_EFFECT + written, HEIGHT);
        let (area, response) = ui.allocate_exact_size(size, Sense::hover());
        let names: Vec<_> = pieces.iter().map(Piece::name).collect();
        let text = format!("{}: {effect}", names.join(" "));
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
        let mut left = area.left();
        for piece in &pieces {
            left += piece.draw(ui, pos2(left, area.center().y)) + GAP;
        }
        let place = area.with_min_x(left + BEFORE_EFFECT);
        let color = Theme::of(ui).secondary;
        line_text(ui, place, effect, font, color, Align2::LEFT_CENTER);
        response
    }

    /// Draws the keys, then what they do.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    pub fn show(&self, ui: &mut Ui) {
        let size = vec2(ui.available_width(), Self::ROW);
        let (area, response) = ui.allocate_exact_size(size, Sense::hover());
        let before = [None]
            .into_iter()
            .chain(self.keys.iter().copied().map(Some));
        let pieces = self.keys.iter().zip(before);
        let pieces: Vec<_> = pieces
            .flat_map(|(part, before)| part.pieces(before))
            .collect();
        let names: Vec<_> = pieces.iter().map(Piece::name).collect();
        let effect = tr(self.effect);
        let text = format!("{}: {effect}", names.join(" ").trim());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
        let mut left = area.left();
        for piece in &pieces {
            left += piece.draw(ui, pos2(left, area.center().y)) + 4.0;
        }
        let start = (area.left() + Self::EFFECT).max(left + 4.0);
        let place = area.with_min_x(start);
        let color = Theme::of(ui).secondary;
        let font = FontId::proportional(12.0);
        line_text(ui, place, effect, font, color, Align2::LEFT_CENTER);
    }
}

impl KeyPart {
    /// What is drawn for it.
    ///
    /// # Arguments
    ///
    /// * `before` - The key that comes before it.
    fn pieces(self, before: Option<Self>) -> Vec<Piece> {
        let right = Piece::Icon(Icon::MouseRight, tr("right click"));
        match self {
            Self::Key(Key::Escape) => vec![Piece::Cap(tr("Esc"))],
            Self::Key(Key::Enter) => vec![Piece::Cap(tr("Enter"))],
            Self::Key(Key::Delete) => vec![Piece::Cap(tr("Del"))],
            Self::Key(key) => vec![Piece::Cap(key.symbol_or_name())],
            Self::Shift => vec![Piece::Cap(tr("Shift"))],
            Self::Alt => vec![Piece::Cap(tr("Alt"))],
            Self::Command if cfg!(target_os = "macos") => vec![Piece::Cap(tr("Cmd"))],
            Self::Command => vec![Piece::Cap(tr("Ctrl"))],
            Self::Digits => vec![Piece::Cap("0"), Piece::Word(tr("to")), Piece::Cap("9")],
            Self::Wheel => vec![Piece::Icon(Icon::MouseWheel, ""), Piece::Word(tr("Wheel"))],
            Self::LeftButton | Self::MiddleButton => self.short(),
            Self::RightButton => match before {
                None => vec![
                    Piece::Icon(Icon::MouseRight, ""),
                    Piece::Word(tr("Right click")),
                ],
                Some(Self::Shift | Self::Command) => vec![Piece::Word("+"), right],
                Some(_) => vec![Piece::Word(tr("or")), right],
            },
        }
    }
}

impl KeyPart {
    /// What is drawn for it in a line that has little room: a button of the mouse is only an icon.
    fn short(self) -> Vec<Piece> {
        let (icon, name) = match self {
            Self::LeftButton => (Icon::MouseLeft, tr("left click")),
            Self::MiddleButton | Self::Wheel => (Icon::MouseWheel, tr("middle button")),
            Self::RightButton => (Icon::MouseRight, tr("right click")),
            _ => return self.pieces(None),
        };
        vec![Piece::Icon(icon, name)]
    }
}

impl Piece {
    /// What a screen reader says.
    fn name(&self) -> &'static str {
        match self {
            Self::Cap(name) | Self::Word(name) | Self::Icon(_, name) => name,
        }
    }

    /// How wide it is.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it goes.
    fn width(&self, ui: &Ui) -> f32 {
        match self {
            Self::Cap(text) => {
                let around = if text.chars().count() > 1 { 14.0 } else { 0.0 };
                (text_width(ui, text, semibold(11.0)).ceil() + around).max(HEIGHT)
            }
            Self::Word(text) => text_width(ui, text, FontId::proportional(12.0)).ceil(),
            Self::Icon(..) => SMALL,
        }
    }

    /// Draws it. Returns its width.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `start` - The middle of its left side.
    fn draw(&self, ui: &Ui, start: egui::Pos2) -> f32 {
        let theme = Theme::of(ui);
        let width = self.width(ui);
        let area = Rect::from_min_size(start - vec2(0.0, HEIGHT / 2.0), vec2(width, HEIGHT));
        let write = |text: &str, font: FontId, color: Color32| {
            line_text(ui, area, text, font, color, Align2::CENTER_CENTER);
        };
        match self {
            Self::Cap(text) => {
                pill(ui, area, theme.button);
                write(text, semibold(11.0), theme.text);
            }
            Self::Word(text) => {
                write(text, FontId::proportional(12.0), theme.secondary);
            }
            Self::Icon(icon, _) => {
                icon.paint(ui, area.center(), SMALL, theme.text);
            }
        }
        width
    }
}
