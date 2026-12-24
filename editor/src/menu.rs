//! What is around the panels.

use crate::{Editor, Layout};
use editor_api::egui::{self, Button, Key, KeyboardShortcut, Modifiers, Panel, Ui};

const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
const REDO_ON_WINDOWS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);

impl Editor {
    pub(crate) fn shortcuts(&mut self, ui: &Ui) {
        // A text being written has its own undo.
        if ui.ctx().text_edit_focused() {
            return;
        }
        let pressed = |shortcut| ui.input_mut(|input| input.consume_shortcut(shortcut));
        // First, or the shorter shortcut would take it.
        if pressed(&REDO) || pressed(&REDO_ON_WINDOWS) {
            self.redo();
        } else if pressed(&UNDO) {
            self.undo();
        }
    }

    pub(crate) fn menu(&mut self, ui: &mut Ui) {
        Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("Edit", |ui| self.edit_menu(ui));
                ui.menu_button("Panels", |ui| self.panels_menu(ui));
            });
        });
    }

    fn edit_menu(&mut self, ui: &mut Ui) {
        let button = |ui: &mut Ui, action: &str, change: Option<&str>, shortcut| {
            let text = format!("{action} {}", change.unwrap_or_default());
            let shortcut = ui.ctx().format_shortcut(shortcut);
            let button = Button::new(text.trim_end()).shortcut_text(shortcut);
            ui.add_enabled(change.is_some(), button).clicked()
        };
        if button(ui, "Undo", self.history.next_undo(), &UNDO) {
            self.undo();
        }
        if button(ui, "Redo", self.history.next_redo(), &REDO) {
            self.redo();
        }
    }

    fn panels_menu(&mut self, ui: &mut Ui) {
        for panel in self.panels.iter() {
            let mut is_open = self.layout.is_open(panel.id);
            if ui.checkbox(&mut is_open, &panel.title).clicked() {
                match is_open {
                    true => self.layout.open(panel.id),
                    false => self.layout.close(panel.id),
                }
            }
        }
        ui.separator();
        if ui.button("Reset layout").clicked() {
            self.layout = Layout::default();
        }
    }

    /// Shows the last message, and the others when it is open.
    pub(crate) fn message_bar(&mut self, ui: &mut Ui) {
        let Some(last) = self.messages.iter().next_back().map(ToString::to_string) else {
            return;
        };
        let mut clear = false;
        Panel::bottom("messages").show(ui, |ui| {
            ui.horizontal(|ui| {
                clear = ui.small_button("Clear").clicked();
                ui.menu_button("All", |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for message in self.messages.iter().rev() {
                            ui.label(message.to_string());
                        }
                    });
                });
                ui.add(egui::Label::new(last).truncate());
            });
        });
        if clear {
            self.messages.clear();
        }
    }
}
