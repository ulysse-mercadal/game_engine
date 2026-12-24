//! Windows over the editor, that inform or ask.

use crate::Editor;
use crate::menus::{Line, shortcut_text};
use crate::scenes::{Next, SceneFile, name_problem};
use editor_api::egui::{
    Align, Align2, FontId, Frame, Id, Layout, Modal, RichText, ScrollArea, Sense, Ui, vec2,
};
use editor_api::ui_kit::{
    Button, ButtonKind, Entry, Icon, Theme, check_box, error_details, icon_button, line_text,
    semibold, size, text,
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

    fn dialog_ui(&mut self, ui: &mut Ui, dialog: &mut Dialog) -> Option<Answer> {
        match dialog {
            Dialog::Extensions => rows_ui(ui, "Extensions chargées", self.extensions()),
            Dialog::Shortcuts => {
                let rows = self.shortcut_rows(ui);
                rows_ui(ui, "Raccourcis", rows)
            }
            Dialog::Assistant => self.assistant_ui(ui),
            Dialog::Open(scenes) => open_ui(ui, scenes),
            Dialog::SaveAs { name, next, error } => save_ui(ui, name, error.as_deref(), &self.file)
                .map(|name| match name {
                    Some(name) => Answer::SaveAs(name, next.clone()),
                    None => Answer::Close,
                }),
            Dialog::Unsaved(next) => unsaved_ui(ui, &self.scene, next),
        }
    }

    fn assistant_ui(&mut self, ui: &mut Ui) -> Option<Answer> {
        title(ui, "Connexion d'une IA");
        let secondary = Theme::of(ui).secondary;
        let help = "Une IA, comme Claude, peut construire des scènes, écrire dans le dossier du \
                    projet et se servir de l'éditeur à votre place. Seuls les programmes de cet \
                    ordinateur peuvent se connecter.";
        ui.label(RichText::new(help).color(secondary));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let label = "Autoriser la connexion";
            if check_box(ui, label, self.preferences.allows_ai) {
                self.preferences.allows_ai = !self.preferences.allows_ai;
            }
            ui.label(label);
        });
        ui.add_space(10.0);
        if let Some(clients) = self.assistants() {
            let state = match clients {
                [] => "Aucune IA n'est connectée.".to_owned(),
                clients => format!("Connecté : {}.", clients.join(", ")),
            };
            ui.label(RichText::new(state).color(secondary));
            ui.add_space(10.0);
        }
        let program = bridge().display().to_string();
        let settings = json!({ "mcpServers": { "game-engine": { "command": program } } });
        let command = format!("claude mcp add game-engine -- \"{program}\"");
        copied_ui(ui, "Avec Claude Code, dans un terminal :", &command);
        copied_ui(
            ui,
            "Avec une autre IA, dans ses réglages MCP :",
            &format!("{settings:#}"),
        );
        let is_closed = buttons(ui, |ui| Button::new("Fermer").show(ui).clicked());
        is_closed.then_some(Answer::Close)
    }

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
                PluginState::Active => "active".to_owned(),
                PluginState::Waiting(missing) => format!("attend {}", missing.join(", ")),
                PluginState::Failed(_) => "arrêtée".to_owned(),
            };
            (format!("{} {}", manifest.id, manifest.version), state)
        });
        let panels = self.panels.manifests();
        let panels = panels.map(|manifest| {
            let name = format!("{} {}", manifest.id, manifest.version);
            (name, "interface".to_owned())
        });
        logic.chain(panels).collect()
    }

    fn shortcut_rows(&mut self, ui: &Ui) -> Vec<(String, String)> {
        let menus = self.menus().into_iter().flat_map(|menu| menu.lines);
        let items = menus.filter_map(Line::item);
        let rows = items.filter_map(|item| {
            let shortcut = shortcut_text(ui, &item.shortcut?);
            Some((item.label, shortcut))
        });
        let mouse = [
            ("Renommer l'objet, dans la hiérarchie", "F2"),
            ("Ajouter à la sélection", "Ctrl ou Maj + clic"),
            ("Sélectionner, déplacer, tourner, redimensionner", "Q W E R"),
            ("Changer de mode de rendu, dans la vue 3D", "1 à 5"),
            ("Aller à l'objet, dans la vue 3D", "F"),
            ("Tourner autour", "clic droit ou du milieu"),
            (
                "Tourner au pavé tactile, sous macOS et Wayland",
                "deux doigts",
            ),
            ("Glisser la vue", "la même chose avec Maj"),
            ("Approcher", "molette, pincer, ou Ctrl + deux doigts"),
            ("Régler un nombre plus finement", "Maj en glissant"),
        ];
        let mouse = mouse.map(|(name, value)| (name.to_owned(), value.to_owned()));
        rows.chain(mouse).collect()
    }
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(semibold(13.0)));
    ui.add_space(8.0);
}

/// The program that AIs start, which is beside this one.
fn bridge() -> PathBuf {
    let name = format!("engine-mcp{}", std::env::consts::EXE_SUFFIX);
    let program = std::env::current_exe().unwrap_or_default();
    program.with_file_name(name)
}

/// A text to copy somewhere else.
fn copied_ui(ui: &mut Ui, help: &str, text: &str) {
    ui.horizontal(|ui| {
        ui.label(help);
        if icon_button(ui, Icon::Duplicate, &format!("Copier : {help}")).clicked() {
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

fn rows_ui(ui: &mut Ui, name: &str, rows: Vec<(String, String)>) -> Option<Answer> {
    title(ui, name);
    ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
        for (name, value) in rows {
            row(ui, &name, &value);
        }
    });
    let is_closed = buttons(ui, |ui| Button::new("Fermer").show(ui).clicked());
    is_closed.then_some(Answer::Close)
}

fn open_ui(ui: &mut Ui, scenes: &[PathBuf]) -> Option<Answer> {
    title(ui, "Ouvrir une scène");
    if scenes.is_empty() {
        ui.label(RichText::new("Le projet n'a pas de scène.").color(Theme::of(ui).muted));
    }
    let chosen = ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
        let chosen = scenes.iter().find(|path| {
            let label = path.with_extension("");
            let label = label.to_string_lossy();
            let entry = Entry::new(&label).icon(Icon::Scene);
            entry.show(ui).clicked()
        });
        chosen.cloned()
    });
    let is_closed = buttons(ui, |ui| Button::new("Annuler").show(ui).clicked());
    let closed = is_closed.then_some(Answer::Close);
    chosen.inner.map(Answer::Open).or(closed)
}

/// Returns the name, or `None` inside if the user gives up.
fn save_ui(
    ui: &mut Ui,
    name: &mut String,
    error: Option<&str>,
    file: &SceneFile,
) -> Option<Option<String>> {
    title(ui, "Enregistrer la scène sous");
    if let Some(new) = text(ui, "Nom de la scène", &**name, name_problem) {
        *name = new;
    }
    let replaces = file.would_replace(name);
    if replaces {
        ui.add_space(8.0);
        let warning = "Une scène a déjà ce nom : elle sera remplacée.";
        ui.colored_label(Theme::of(ui).error, warning);
    }
    if let Some(error) = error {
        ui.add_space(8.0);
        error_details(ui, error, WIDTH);
    }
    let is_valid = name_problem(name).is_none();
    buttons(ui, |ui| {
        let save = match replaces {
            true => Button::new("Remplacer").kind(ButtonKind::Risky),
            false => Button::new("Enregistrer").kind(ButtonKind::Main),
        };
        let save = ui.add_enabled_ui(is_valid, |ui| save.show(ui)).inner;
        let cancel = Button::new("Annuler").show(ui);
        match (save.clicked(), cancel.clicked()) {
            (true, _) => Some(Some(name.clone())),
            (_, true) => Some(None),
            _ => None,
        }
    })
}

fn unsaved_ui(ui: &mut Ui, scene: &str, next: &Next) -> Option<Answer> {
    title(ui, &format!("Enregistrer « {scene} » ?"));
    let help = "Les changements qui ne sont pas enregistrés seront perdus.";
    ui.label(RichText::new(help).color(Theme::of(ui).secondary));
    buttons(ui, |ui| {
        let save = Button::new("Enregistrer").kind(ButtonKind::Main).show(ui);
        let cancel = Button::new("Annuler").show(ui);
        let give_up = Button::new("Ne pas enregistrer").kind(ButtonKind::Risky);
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
