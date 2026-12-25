//! The script as text.

use crate::actions::WriteProtocol;
use crate::file::SceneScript;
use editor_api::egui::text::{LayoutJob, TextFormat};
use editor_api::egui::{
    Align2, Color32, FontId, Frame, Galley, Margin, Rect, ScrollArea, TextBuffer, TextEdit, Ui,
    pos2, vec2,
};
use editor_api::ui_kit::{Button, Theme, tr, tr_with};
use network_script_types::{Script, WordKind, words};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

/// For the numbers of the lines.
const MARGIN: i8 = 40;

#[derive(Default)]
pub struct CodeEditor {
    draft: Draft,
    /// What the files of other scenes do not have yet.
    others: BTreeMap<Place, Draft>,
    is_written: bool,
    /// Why it is not Lua, with the text that this is about.
    problem: (String, Option<String>),
}

/// The folder of the assets, and the path from there.
type Place = (PathBuf, String);

/// What the user writes for a file.
#[derive(Default)]
struct Draft {
    text: String,
    place: Place,
    /// What was in the file.
    source: Option<String>,
    /// It was sent to the file, which should have it now.
    is_sent: bool,
}

impl Draft {
    fn is_changed(&self) -> bool {
        self.text != self.source.as_deref().unwrap_or_default()
    }

    /// Takes what is in the file.
    ///
    /// # Arguments
    ///
    /// * `file` - The file.
    fn take(&mut self, file: &SceneScript) {
        self.source.clone_from(&file.text);
        self.text = file.text.clone().unwrap_or_default();
        self.is_sent = false;
    }

    fn send(&mut self) -> WriteProtocol {
        self.is_sent = true;
        WriteProtocol {
            script: Some(self.place.1.clone()),
            text: self.text.clone(),
            expected: Some(self.source.clone().unwrap_or_default()),
        }
    }
}

impl CodeEditor {
    /// Shows the text of a file, that the user can change. Returns what to write once
    /// they leave it. Nothing is written while it is disabled, and the text waits.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `file` - The file.
    pub fn ui(&mut self, ui: &mut Ui, file: &SceneScript) -> Option<WriteProtocol> {
        let can_write = ui.is_enabled();
        let left = self.show(file, can_write);
        let is_saved = Some(&self.draft.text) == file.text.as_ref();
        if is_saved || !self.draft.is_changed() {
            self.draft.take(file);
        }
        if self.problem.0 != self.draft.text {
            let problem = Script::parse(&*self.draft.text).err();
            let problem = problem.map(|it| it.to_string());
            self.problem = (self.draft.text.clone(), problem);
        }
        if let Some(problem) = &self.problem.1 {
            let text = tr_with("Line {problem}", &[("problem", problem)]);
            ui.colored_label(Theme::of(ui).error, text);
        }
        let is_refused = self.draft.is_sent && !self.is_written;
        let wants_again = is_refused && self.ask(ui, file);
        let area = ScrollArea::both().auto_shrink(false);
        self.is_written = area.show(ui, |ui| self.edit(ui)).inner;
        let is_left = !self.is_written && self.draft.is_changed() && !self.draft.is_sent;
        left.or_else(|| (can_write && (is_left || wants_again)).then(|| self.draft.send()))
    }

    /// Goes to the text of a file. Returns what to write in the one that was shown.
    ///
    /// The file of another project cannot be written from here: its text is kept until
    /// the user comes back to it.
    ///
    /// # Arguments
    ///
    /// * `file` - The file.
    /// * `can_write` - Whether something can be written now.
    fn show(&mut self, file: &SceneScript, can_write: bool) -> Option<WriteProtocol> {
        let place = (file.folder.clone(), file.path.clone());
        if self.draft.place == place {
            return None;
        }
        let next = self.others.remove(&place).unwrap_or_else(|| Draft {
            place: place.clone(),
            ..Draft::default()
        });
        let mut left = std::mem::replace(&mut self.draft, next);
        self.is_written = false;
        if !left.is_changed() {
            return None;
        }
        let is_near = left.place.0 == place.0;
        let write = (can_write && is_near && !left.is_sent).then(|| left.send());
        self.others.insert(left.place.clone(), left);
        write
    }

    /// Tells that the text could not be written, for example since another program
    /// changed the file. Returns whether to write it in place of what is there.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `file` - The file.
    fn ask(&mut self, ui: &mut Ui, file: &SceneScript) -> bool {
        let text = tr("The file does not have what you wrote here.");
        ui.colored_label(Theme::of(ui).warning, text);
        let (keep, forget) = ui
            .horizontal(|ui| {
                let keep = Button::new(tr("Write it")).show(ui).clicked();
                (keep, Button::new(tr("Take the file")).show(ui).clicked())
            })
            .inner;
        if keep {
            self.draft.source.clone_from(&file.text);
        }
        if forget {
            self.draft.take(file);
        }
        keep
    }

    /// The field that holds the text. Returns whether the user is still writing.
    ///
    /// Each file has its own undo.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    fn edit(&mut self, ui: &mut Ui) -> bool {
        let theme = Theme::of(ui);
        let mut layouter = |ui: &Ui, text: &dyn TextBuffer, _: f32| {
            let job = color(text.as_str(), theme);
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let margin = Margin {
            left: MARGIN,
            ..Margin::same(6)
        };
        let space = ui.available_size();
        let edit = TextEdit::multiline(&mut self.draft.text)
            .id_salt(("network.code", &self.draft.place))
            .code_editor()
            .desired_width(f32::INFINITY)
            .min_size(vec2(space.x, space.y - 4.0))
            .frame(Frame::NONE.inner_margin(margin))
            .hint_text(tr("Write the protocol here"))
            .layouter(&mut layouter);
        let output = edit.show(ui);
        number_lines(ui, output.galley_pos.y, &output.galley);
        output.response.has_focus()
    }
}

/// The text with a color for each kind of word.
///
/// # Arguments
///
/// * `text` - The text, in Lua.
/// * `theme` - The colors of the editor.
fn color(text: &str, theme: &Theme) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    for word in words(text) {
        let color = match word.kind {
            WordKind::Comment => theme.muted,
            WordKind::Text => theme.green_text,
            WordKind::Number => theme.axes[1],
            WordKind::Keyword => theme.axes[2],
            WordKind::Name => theme.text,
            WordKind::Other => theme.secondary,
        };
        job.append(&text[word.span], 0.0, format(color));
    }
    job
}

/// A text of the size of the code.
///
/// # Arguments
///
/// * `color` - Its color.
fn format(color: Color32) -> TextFormat {
    TextFormat::simple(FontId::monospace(12.0), color)
}

/// Writes the number of each line, on the left.
///
/// # Arguments
///
/// * `ui` - Where the text is.
/// * `top` - Where the text starts on the screen.
/// * `galley` - The text, once it is laid out.
fn number_lines(ui: &Ui, top: f32, galley: &Arc<Galley>) {
    let theme = Theme::of(ui);
    let left = ui.min_rect().left();
    for (index, row) in galley.rows.iter().enumerate() {
        let row = row.rect();
        let place = Rect::from_min_size(
            pos2(left, top + row.top()),
            vec2(f32::from(MARGIN) - 12.0, row.height()),
        );
        if ui.is_rect_visible(place) {
            let number = (index + 1).to_string();
            let font = FontId::monospace(10.0);
            let painter = ui.painter();
            painter.text(
                place.right_center(),
                Align2::RIGHT_CENTER,
                number,
                font,
                theme.disabled,
            );
        }
    }
}
