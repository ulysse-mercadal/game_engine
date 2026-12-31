//! Windows over the editor, that inform or ask.

use crate::Editor;
use crate::bridge::Bridge;
use crate::menus::shortcut_text;
use crate::project_files::shown;
use crate::scenes::{Next, SceneFile, name_problem};
use editor_api::egui::{
    Align, Align2, FontId, Frame, Id, Layout, Modal, RichText, ScrollArea, Sense, Ui, vec2,
};
use editor_api::ui_kit::{
    Button, ButtonKind, Entry, Icon, Theme, check_box, error_details, icon_button, line_text,
    semibold, size, text, text_being_written, tr, tr_with,
};
use engine::PluginState;
use serde_json::json;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    Extensions,
    Shortcuts,
    /// Lets an AI use the editor.
    Assistant,
    /// Asks which of these scenes to open.
    Open(Vec<PathBuf>),
    /// Asks for the name of the scene.
    SaveAs {
        name: String,
        next: Option<Next>,
        /// Why the last try failed.
        error: Option<String>,
    },
    /// Asks what to do with the changes.
    Unsaved(Next),
}

/// What the user answers.
enum Answer {
    Open(PathBuf),
    SaveAs(String, Option<Next>),
    Save(Next),
    GiveUpChanges(Next),
    Close,
}

const WIDTH: f32 = 380.0;

impl Editor {
    /// Shows the dialog that is open, and does what the user answers.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    pub(crate) fn show_dialog(&mut self, ui: &mut Ui) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let frame = Frame::popup(ui.style()).inner_margin(16.0);
        let modal = Modal::new(Id::unique("dialog")).frame(frame);
        let modal = modal.show(ui.ctx(), |ui| {
            ui.set_width(WIDTH);
            ui.spacing_mut().item_spacing.y = 0.0;
            self.dialog_ui(ui, &mut dialog)
        });
        let closed = modal.should_close().then_some(Answer::Close);
        match modal.inner.or(closed) {
            None => self.dialog = Some(dialog),
            Some(answer) => self.answer(ui, answer),
        }
    }

    /// What is inside a dialog. Returns what the user answers.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `dialog` - The dialog.
    fn dialog_ui(&mut self, ui: &mut Ui, dialog: &mut Dialog) -> Option<Answer> {
        match dialog {
            Dialog::Extensions => rows_ui(ui, tr("Loaded extensions"), self.extensions()),
            Dialog::Shortcuts => {
                let rows = self.shortcut_rows(ui);
                rows_ui(ui, tr("Shortcuts"), rows)
            }
            Dialog::Assistant => self.assistant_ui(ui),
            Dialog::Open(scenes) => open_ui(ui, scenes),
            Dialog::SaveAs { name, next, error } => save_ui(ui, name, error.as_deref(), &self.file)
                .map(|name| match name {
                    Some(name) => Answer::SaveAs(name, next.clone()),
                    None => Answer::Close,
                }),
            Dialog::Unsaved(next) => {
                let is_replaced = self.file.is_replaced(next);
                unsaved_ui(ui, self.scene_name(), next, is_replaced)
            }
        }
    }

    /// The dialog that connects an AI.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    fn assistant_ui(&mut self, ui: &mut Ui) -> Option<Answer> {
        title(ui, tr("Connect an AI"));
        let secondary = Theme::of(ui).secondary;
        let help = tr(
            "An AI, such as Claude, can build scenes, write in the folder of the project and use \
             the editor for you. Only the programs of this computer can connect.",
        );
        ui.label(RichText::new(help).color(secondary));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let label = tr("Allow the connection");
            if check_box(ui, label, self.preferences.allows_ai) {
                self.preferences.allows_ai = !self.preferences.allows_ai;
            }
            ui.label(label);
        });
        ui.add_space(10.0);
        if let Some(clients) = self.assistants() {
            let state = match clients {
                [] => tr("No AI is connected.").to_owned(),
                clients => tr_with("Connected: {names}.", &[("names", &clients.join(", "))]),
            };
            ui.label(RichText::new(state).color(secondary));
            ui.add_space(10.0);
        }
        let Bridge { program, arguments } = Bridge::find();
        let server = json!({ "command": program, "args": arguments });
        let settings = json!({ "mcpServers": { "game-engine": server } });
        let words = [format!("\"{program}\"")].into_iter().chain(arguments);
        let words: Vec<_> = words.collect();
        let command = format!("claude mcp add game-engine -- {}", words.join(" "));
        copied_ui(ui, tr("With Claude Code, in a terminal:"), &command);
        copied_ui(
            ui,
            tr("With another AI, in its MCP settings:"),
            &format!("{settings:#}"),
        );
        let is_closed = buttons(ui, |ui| Button::new(tr("Close")).show(ui).clicked());
        is_closed.then_some(Answer::Close)
    }

    /// Does what the user answered to a dialog.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `answer` - The answer.
    fn answer(&mut self, ui: &Ui, answer: Answer) {
        match answer {
            Answer::Open(path) => self.open_or_report(&path),
            Answer::SaveAs(name, next) => {
                let path = self.file.path_for(&name);
                self.save_scene_to(ui.ctx(), path, next);
            }
            Answer::Save(next) => self.save_scene(ui.ctx(), Some(next)),
            Answer::GiveUpChanges(next) => self.go_on(ui.ctx(), next),
            Answer::Close => {}
        }
    }

    fn extensions(&self) -> Vec<(String, String)> {
        let logic = self.engine.plugins().map(|plugin| {
            let manifest = plugin.manifest;
            let state = match plugin.state {
                PluginState::Active => tr("running").to_owned(),
                PluginState::Waiting(missing) => {
                    tr_with("waits for {names}", &[("names", &missing.join(", "))])
                }
                PluginState::Failed(_) => tr("stopped").to_owned(),
            };
            (format!("{} {}", manifest.id, manifest.version), state)
        });
        let panels = self.panels.manifests();
        let panels = panels.map(|manifest| {
            let name = format!("{} {}", manifest.id, manifest.version);
            (name, tr("panels").to_owned())
        });
        logic.chain(panels).collect()
    }

    /// What can be done with the keyboard and the mouse, with how.
    ///
    /// # Arguments
    ///
    /// * `ui` - Any part of the window, which knows how the keys are called.
    fn shortcut_rows(&mut self, ui: &Ui) -> Vec<(String, String)> {
        let rows = self.menu_shortcuts().into_iter();
        let rows = rows.map(|(shortcut, label)| (label, shortcut_text(ui, &shortcut)));
        let [next, previous, add, closer] = match ui.ctx().os().is_mac() {
            true => [
                "Cmd + Page Down",
                "Cmd + Page Up",
                "Cmd or Shift + click",
                "wheel, pinch, or Cmd + two fingers",
            ],
            false => [
                "Ctrl + Page Down",
                "Ctrl + Page Up",
                "Ctrl or Shift + click",
                "wheel, pinch, or Ctrl + two fingers",
            ],
        };
        let mouse = [
            ("Next workspace", next),
            ("Previous workspace", previous),
            ("Rename the object, in the hierarchy", "F2"),
            ("Add to the selection", add),
            ("Select, move, rotate, resize", "Q W E R"),
            ("Change how the scene is drawn, in the 3D view", "Z"),
            ("Go to the object, in the 3D view", "F"),
            ("Turn around", "right or middle button"),
            ("Turn with a trackpad, on macOS and Wayland", "two fingers"),
            ("Pan the view", "the same with Shift"),
            ("Go closer", closer),
            ("Change a number more precisely", "Shift while dragging"),
        ];
        let mouse = mouse.map(|(name, value)| (tr(name).to_owned(), tr(value).to_owned()));
        rows.chain(mouse).collect()
    }
}

/// The title of a dialog.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `text` - The title.
fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(semibold(13.0)));
    ui.add_space(8.0);
}

/// A text to copy somewhere else, with a button that does it.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `help` - What it is for.
/// * `text` - The text.
fn copied_ui(ui: &mut Ui, help: &str, text: &str) {
    ui.horizontal(|ui| {
        ui.label(help);
        if icon_button(
            ui,
            Icon::Duplicate,
            &tr_with("Copy: {help}", &[("help", &help)]),
        )
        .clicked()
        {
            ui.ctx().copy_text(text.to_owned());
        }
    });
    let theme = Theme::of(ui);
    let frame = Frame::new()
        .fill(theme.field)
        .corner_radius(9.0)
        .inner_margin(8.0);
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(text).font(FontId::monospace(11.0)));
    });
    ui.add_space(8.0);
}

/// Buttons on the right, from the last one.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `content` - Draws the buttons.
fn buttons<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(12.0);
    let space = vec2(ui.available_width(), size::FIELD);
    let layout = Layout::right_to_left(Align::Center);
    ui.allocate_ui_with_layout(space, layout, |ui| {
        ui.spacing_mut().item_spacing.x = size::GAP;
        content(ui)
    })
    .inner
}

/// A dialog that only shows lines.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - Its title.
/// * `rows` - What each line has on the left and on the right.
fn rows_ui(ui: &mut Ui, name: &str, rows: Vec<(String, String)>) -> Option<Answer> {
    title(ui, name);
    ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
        for (name, value) in rows {
            row(ui, &name, &value);
        }
    });
    let is_closed = buttons(ui, |ui| Button::new(tr("Close")).show(ui).clicked());
    is_closed.then_some(Answer::Close)
}

/// The dialog that opens a scene.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `scenes` - The scenes of the project.
fn open_ui(ui: &mut Ui, scenes: &[PathBuf]) -> Option<Answer> {
    title(ui, tr("Open a scene"));
    if scenes.is_empty() {
        ui.label(RichText::new(tr("The project has no scene.")).color(Theme::of(ui).muted));
    }
    let chosen = ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
        let chosen = scenes.iter().find(|path| {
            let label = shown(&path.with_extension(""));
            let entry = Entry::new(&label).icon(Icon::Scene);
            entry.show(ui).clicked()
        });
        chosen.cloned()
    });
    let is_closed = buttons(ui, |ui| Button::new(tr("Cancel")).show(ui).clicked());
    let closed = is_closed.then_some(Answer::Close);
    chosen.inner.map(Answer::Open).or(closed)
}

/// The dialog that chooses the name of a scene. Returns the name, or `None` inside if
/// the user gives up.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - What the user writes.
/// * `error` - Why the scene could not be saved the last time.
/// * `file` - The file of the scene, which tells if another one has this name.
fn save_ui(
    ui: &mut Ui,
    name: &mut String,
    error: Option<&str>,
    file: &SceneFile,
) -> Option<Option<String>> {
    title(ui, tr("Save the scene as"));
    let field = tr("Name of the scene");
    let left = text_being_written(ui, field);
    let accepted = text(ui, field, &**name, name_problem);
    let draft = text_being_written(ui, field).or(left);
    let written = accepted.clone().or(draft);
    let written = written.unwrap_or_else(|| name.clone());
    if let Some(accepted) = accepted {
        *name = accepted;
    }
    let replaces = file.would_replace(&written);
    if replaces {
        ui.add_space(8.0);
        let warning = tr("A scene already has this name: it will be replaced.");
        ui.colored_label(Theme::of(ui).error, warning);
    }
    if let Some(error) = error {
        ui.add_space(8.0);
        error_details(ui, error, WIDTH);
    }
    let is_valid = name_problem(&written).is_none();
    buttons(ui, |ui| {
        let save = match replaces {
            true => Button::new(tr("Replace")).kind(ButtonKind::Risky),
            false => Button::new(tr("Save")).kind(ButtonKind::Main),
        };
        let save = ui.add_enabled_ui(is_valid, |ui| save.show(ui)).inner;
        let cancel = Button::new(tr("Cancel")).show(ui);
        match (save.clicked(), cancel.clicked()) {
            (true, _) => Some(Some(written)),
            (_, true) => Some(None),
            _ => None,
        }
    })
}

/// The dialog for a scene with changes that are not saved.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `scene` - Its name.
/// * `next` - What comes after the answer.
/// * `is_replaced` - Whether someone else wrote its file meanwhile.
fn unsaved_ui(ui: &mut Ui, scene: &str, next: &Next, is_replaced: bool) -> Option<Answer> {
    title(ui, &tr_with("Save “{scene}”?", &[("scene", &scene)]));
    if is_replaced {
        let warning = tr(
            "Its file was replaced meanwhile, by another program or an import. Save your changes \
             under another name to keep both.",
        );
        ui.colored_label(Theme::of(ui).error, warning);
        ui.add_space(8.0);
    }
    let help = tr("Changes that are not saved will be lost.");
    ui.label(RichText::new(help).color(Theme::of(ui).secondary));
    buttons(ui, |ui| {
        let save = match is_replaced {
            true => tr("Save as…"),
            false => tr("Save"),
        };
        let save = Button::new(save).kind(ButtonKind::Main).show(ui);
        let cancel = Button::new(tr("Cancel")).show(ui);
        let give_up = Button::new(tr("Do not save")).kind(ButtonKind::Risky);
        let give_up = give_up.show(ui);
        let answers = [
            (save, Answer::Save(next.clone())),
            (cancel, Answer::Close),
            (give_up, Answer::GiveUpChanges(next.clone())),
        ];
        let mut answers = answers.into_iter();
        answers.find_map(|(button, answer)| button.clicked().then_some(answer))
    })
}

/// A line with a text on each side.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - The one on the left.
/// * `value` - The one on the right.
fn row(ui: &mut Ui, name: &str, value: &str) {
    let theme = Theme::of(ui);
    let space = vec2(ui.available_width(), size::ROW);
    let (area, _) = ui.allocate_exact_size(space, Sense::hover());
    let font = FontId::proportional(12.0);
    line_text(ui, area, name, font, theme.text, Align2::LEFT_CENTER);
    let font = FontId::monospace(11.0);
    line_text(ui, area, value, font, theme.muted, Align2::RIGHT_CENTER);
    let line = area.with_min_y(area.bottom() - 1.0);
    ui.painter().rect_filled(line, 0.0, theme.line);
}
