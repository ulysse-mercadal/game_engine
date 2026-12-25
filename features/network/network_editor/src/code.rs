//! The script as text.

use crate::file::{SceneScript, WriteScript};
use editor_api::egui::text::{LayoutJob, TextFormat};
use editor_api::egui::{
    Align2, Color32, FontId, Frame, Galley, Margin, Rect, ScrollArea, TextBuffer, TextEdit, Ui,
    pos2, vec2,
};
use editor_api::ui_kit::{Button, Theme, tr, tr_with};
use network_script_types::{Script, WordKind, words};
use std::sync::Arc;

/// For the numbers of the lines.
const MARGIN: i8 = 40;

#[derive(Default)]
pub struct CodeEditor {
    text: String,
    /// The file that the text comes from.
    source: Source,
    is_written: bool,
    /// It was sent to the file, which should have it now.
    is_sent: bool,
    /// Why it is not Lua, with the text that this is about.
    problem: (String, Option<String>),
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Source {
    path: String,
    text: Option<String>,
}

impl CodeEditor {
    /// Returns what to write once the user leaves the text.
    pub fn ui(&mut self, ui: &mut Ui, file: &SceneScript) -> Option<WriteScript> {
        let now = Source {
            path: file.path.clone(),
            text: file.text.clone(),
        };
        let is_saved = Some(&self.text) == now.text.as_ref() && self.source.path == now.path;
        if is_saved || !self.is_changed() {
            self.source = now.clone();
            self.text = now.text.clone().unwrap_or_default();
            self.is_sent = false;
        }
        if self.problem.0 != self.text {
            let problem = Script::parse(&*self.text).err();
            self.problem = (self.text.clone(), problem.map(|it| it.to_string()));
        }
        if let Some(problem) = &self.problem.1 {
            let text = tr_with("Line {problem}", &[("problem", problem)]);
            ui.colored_label(Theme::of(ui).error, text);
        }
        let is_refused = self.is_sent && !self.is_written;
        let wants_again = is_refused && self.ask(ui, &now);
        let area = ScrollArea::both().auto_shrink(false);
        self.is_written = area.show(ui, |ui| self.edit(ui)).inner;
        let is_left = !self.is_written && self.is_changed() && !self.is_sent;
        (is_left || wants_again).then(|| {
            self.is_sent = true;
            let Source { path, text } = self.source.clone();
            WriteScript::new(path, text, self.text.clone())
        })
    }

    fn is_changed(&self) -> bool {
        self.text != self.source.text.as_deref().unwrap_or_default()
    }

    /// The text could not be written, for example since another program changed the file.
    /// Returns whether to write it in place of what is there.
    fn ask(&mut self, ui: &mut Ui, now: &Source) -> bool {
        let text = tr("The file does not have what you wrote here.");
        ui.colored_label(Theme::of(ui).warning, text);
        let (keep, forget) = ui
            .horizontal(|ui| {
                let keep = Button::new(tr("Write it")).show(ui).clicked();
                (keep, Button::new(tr("Take the file")).show(ui).clicked())
            })
            .inner;
        if keep || forget {
            self.source = now.clone();
        }
        if forget {
            self.text = now.text.clone().unwrap_or_default();
            self.is_sent = false;
        }
        keep
    }

    /// Returns whether the user is still writing.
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
        let edit = TextEdit::multiline(&mut self.text)
            .id_salt("network.code")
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

fn format(color: Color32) -> TextFormat {
    TextFormat::simple(FontId::monospace(12.0), color)
}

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
