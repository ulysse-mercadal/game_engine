//! Windows over the editor, that only inform.

use crate::Editor;
use crate::menus::{Line, shortcut_text};
use editor_api::egui::{Align2, FontId, Frame, Id, Modal, RichText, ScrollArea, Sense, Ui, vec2};
use editor_api::ui_kit::{Button, Theme, line_text, semibold, size};
use engine::PluginState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    Extensions,
    Shortcuts,
}

const WIDTH: f32 = 380.0;

impl Editor {
    pub(crate) fn show_dialog(&mut self, ui: &mut Ui) {
        let Some(dialog) = self.dialog else {
            return;
        };
        let (title, rows) = match dialog {
            Dialog::Extensions => ("Extensions chargées", self.extensions()),
            Dialog::Shortcuts => ("Raccourcis", self.shortcut_rows(ui)),
        };
        let frame = Frame::popup(ui.style()).inner_margin(16.0);
        let modal = Modal::new(Id::unique("dialog")).frame(frame);
        let modal = modal.show(ui.ctx(), |ui| {
            ui.set_width(WIDTH);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(title).font(semibold(13.0)));
            ui.add_space(8.0);
            ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for (name, value) in rows {
                    row(ui, &name, &value);
                }
            });
            ui.add_space(12.0);
            Button::new("Fermer").show(ui).clicked()
        });
        if modal.inner || modal.should_close() {
            self.dialog = None;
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
            ("Tourner autour", "clic du milieu ou droit"),
            ("Glisser la vue", "Maj + clic du milieu ou droit"),
            ("Approcher", "molette"),
            ("Régler un nombre plus finement", "Maj en glissant"),
        ];
        let mouse = mouse.map(|(name, value)| (name.to_owned(), value.to_owned()));
        rows.chain(mouse).collect()
    }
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
