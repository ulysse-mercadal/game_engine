//! Shows what happened to the files that were imported.

use editor_api::egui::{ScrollArea, Ui};
use editor_api::{EditorPlugin, EditorRegistrar, Panel, PanelContext, Place, export_editor_plugin};
use engine_api::Manifest;
use import_types::{ImportReport, ImportReports};

#[derive(Default)]
struct ImportEditor;

export_editor_plugin!(ImportEditor);

impl EditorPlugin for ImportEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("import_editor", env!("CARGO_PKG_VERSION")).depends_on("import")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.panel("import.reports", Place::Bottom, ReportsPanel);
    }
}

struct ReportsPanel;

impl Panel for ReportsPanel {
    fn title(&self) -> &str {
        "Imported files"
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let reports = ctx.world.resource::<ImportReports>();
        let reports = reports.iter().flat_map(|reports| &reports.0);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (path, report) in reports {
                report_ui(ui, path, report);
            }
        });
    }
}

fn report_ui(ui: &mut Ui, path: &str, report: &ImportReport) {
    match report {
        Ok(warnings) => {
            ui.label(path);
            for warning in warnings {
                ui.indent(path, |ui| {
                    ui.colored_label(ui.visuals().warn_fg_color, warning)
                });
            }
        }
        Err(error) => {
            let text = format!("{path}: {error}");
            ui.colored_label(ui.visuals().error_fg_color, text);
        }
    }
}
