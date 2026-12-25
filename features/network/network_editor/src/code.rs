//! The script as text.

use crate::file::SceneScript;
use editor_api::egui::text::{LayoutJob, TextFormat};
use editor_api::egui::{
    Align2, Color32, FontId, Frame, Galley, Margin, Rect, ScrollArea, TextBuffer, TextEdit, Ui,
    pos2, vec2,
};
use editor_api::ui_kit::{Theme, tr, tr_with};
use network_script_types::{Script, WordKind, words};
use std::sync::Arc;

/// For the numbers of the lines.
const MARGIN: i8 = 40;

#[derive(Default)]
pub struct CodeEditor {
    text: String,
    /// The version of the file that the text comes from.
    revision: Option<(String, u64)>,
    is_written: bool,
}

impl CodeEditor {
    /// Returns the new text once the user leaves it.
    pub fn ui(&mut self, ui: &mut Ui, file: &SceneScript) -> Option<String> {
        let revision = Some((file.path.clone(), file.revision));
        if self.revision != revision && !self.is_written {
            self.text.clone_from(&file.text);
            self.revision = revision;
        }
        let problem = Script::parse(&*self.text).err();
        if let Some(problem) = &problem {
            let text = tr_with("Line {problem}", &[("problem", problem)]);
            ui.colored_label(Theme::of(ui).error, text);
        }
        let area = ScrollArea::both().auto_shrink(false);
        let response = area.show(ui, |ui| self.edit(ui)).inner;
        self.is_written = response;
        let is_changed = !self.is_written && self.text != file.text;
        is_changed.then(|| {
            // Read again after the command, even if it fails.
            self.revision = None;
            self.text.clone()
        })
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
