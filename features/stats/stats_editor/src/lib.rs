//! Shows what each frame costs.

use editor_api::egui::{Grid, RichText, ScrollArea, Ui};
use editor_api::{EditorPlugin, EditorRegistrar, Panel, PanelContext, Place, export_editor_plugin};
use engine_api::Manifest;
use std::time::Duration;

#[derive(Default)]
struct StatsEditor;

export_editor_plugin!(StatsEditor);

impl EditorPlugin for StatsEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("stats_editor", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.panel("stats.frame", Place::Bottom, StatsPanel);
    }
}

struct StatsPanel;

impl Panel for StatsPanel {
    fn title(&self) -> &str {
        "Statistics"
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let stats = ctx.stats;
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let parts = [
                ("Systems", stats.update),
                ("Panels", stats.panels),
                ("Images", stats.render),
            ];
            let parts = parts.map(|(name, time)| [name.to_owned(), milliseconds(time)]);
            table(ui, "frame", ["Part of the frame", "Time"], parts);
            let systems = stats.systems.iter().map(|system| {
                let phase = format!("{:?}", system.phase);
                [system.name.clone(), phase, milliseconds(system.average)]
            });
            table(ui, "systems", ["System", "Phase", "Average time"], systems);
            let used = stats.components.iter().filter(|it| it.count > 0);
            let components = used.map(|component| {
                let memory = format!("{:.1} KiB", component.memory_bytes as f64 / 1024.0);
                [component.id.to_owned(), component.count.to_string(), memory]
            });
            table(
                ui,
                "components",
                ["Component", "Entities", "Memory"],
                components,
            );
        });
    }
}

fn table<const N: usize>(
    ui: &mut Ui,
    id: &str,
    header: [&str; N],
    rows: impl IntoIterator<Item = [String; N]>,
) {
    let spacing = [24.0, 4.0];
    Grid::new(id).striped(true).spacing(spacing).show(ui, |ui| {
        for title in header {
            ui.label(RichText::new(title).strong());
        }
        ui.end_row();
        for row in rows {
            for cell in row {
                ui.label(cell);
            }
            ui.end_row();
        }
    });
    ui.add_space(12.0);
}

fn milliseconds(time: Duration) -> String {
    format!("{:.3} ms", time.as_secs_f64() * 1000.0)
}
