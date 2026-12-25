//! Shows what happened to the files that were imported.

mod picture;

use asset_editor_types::{AssetKind, AssetKinds};
use editor_api::egui::{Align2, FontId, ScrollArea, Sense, Ui, vec2};
use editor_api::ui_kit::{Icon, Language, SMALL, Theme, empty_state, line_text, tr, tr_with};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, Level, Panel, PanelContext,
    Place, Thumbnail, WorldView, export_editor_plugin,
};
use engine_api::{Assets, Extension, Extensions, Manifest, Spawn};
use import_types::{ImportReport, ImportReports, Importer, Importers, Model};
use picture::ModelPicture;
use scene_types::Name;
use std::path::Path;

#[derive(Default)]
struct ImportEditor;

export_editor_plugin!(ImportEditor);

impl EditorPlugin for ImportEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("import_editor", env!("CARGO_PKG_VERSION")).depends_on("import")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.panel("import.reports", Place::Bottom, ReportsPanel);
        let path = FieldLook::new("path", "File").kind(FieldKind::File(ModelFiles::ID));
        registrar.provide::<AssetKinds>(Box::new(ModelFiles));
        registrar.component(
            ComponentLook::new("import.model", Icon::Mesh)
                .named("Model")
                .field(path),
        );
        registrar.component(ComponentLook::hidden("import.spawned"));
        registrar.component(ComponentLook::hidden("import.part"));
    }
}

/// The models of the project, among its files.
struct ModelFiles;

impl ModelFiles {
    const ID: &str = "import.model";
}

impl AssetKind for ModelFiles {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn label(&self) -> &'static str {
        "Models"
    }

    fn icon(&self) -> Icon {
        Icon::Mesh
    }

    /// Those that the plugins of the engine can read.
    fn extensions(&self, world: WorldView) -> Vec<String> {
        let Some(extensions) = world.resource::<Extensions>() else {
            return Vec::new();
        };
        let known = extensions.get::<Importers>();
        let known = known.filter_map(|importer| importer.call(|it| to_texts(it.extensions())));
        known.flatten().collect()
    }

    fn spawn(&self, path: &str) -> Option<Spawn> {
        let name = Path::new(path).file_stem()?.to_string_lossy();
        let model = Model {
            path: path.to_owned(),
        };
        let name = Name(name.into_owned());
        Some(Spawn::default().with(&name).with(&model))
    }

    fn related(&self, world: WorldView, file: &Path) -> Result<Vec<String>, String> {
        let Some(extensions) = world.resource::<Extensions>() else {
            return Ok(Vec::new());
        };
        let importer = find_importer(&extensions, file);
        let related = importer.and_then(|importer| importer.call(|it| it.related(file)));
        let related = related.unwrap_or_else(|| Ok(Vec::new()));
        related.map_err(|error| error.to_string())
    }

    fn thumbnail(&self, world: WorldView, path: &str) -> Option<Box<dyn Thumbnail>> {
        let extensions = world.resource::<Extensions>()?;
        Some(Box::new(ModelPicture {
            importer: find_importer(&extensions, Path::new(path))?.share(),
            folder: world.resource::<Assets>()?.folder.clone(),
            path: path.to_owned(),
        }))
    }
}

/// The plugin that knows the format of a file.
///
/// # Arguments
///
/// * `extensions` - Where the importers are.
/// * `file` - The file.
fn find_importer<'a>(
    extensions: &'a Extensions,
    file: &Path,
) -> Option<Extension<'a, dyn Importer>> {
    let extension = file.extension().unwrap_or_default();
    let extension = extension.to_string_lossy().to_lowercase();
    let reads = |it: &dyn Importer| it.extensions().contains(&extension.as_str());
    let mut known = extensions.get::<Importers>();
    known.find(|importer| importer.call(reads) == Some(true))
}

/// The same names, as texts that are owned.
///
/// # Arguments
///
/// * `names` - The names.
fn to_texts(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

struct ReportsPanel;

impl Panel for ReportsPanel {
    fn title(&self) -> &str {
        "Imported files"
    }

    fn icon(&self) -> Icon {
        Icon::File
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let reports = ctx.world.resource::<ImportReports>();
        let reports: Vec<_> = reports.iter().flat_map(|reports| &reports.0).collect();
        if reports.is_empty() {
            let help = tr("The files that the scene uses will appear here.");
            empty_state(ui, Icon::File, tr("No imported file"), help);
            return;
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (path, report) in reports {
                report_ui(ui, path, report);
            }
        });
    }
}

/// Writes what became of a file.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `path` - The file.
/// * `report` - What became of it.
fn report_ui(ui: &mut Ui, path: &str, report: &ImportReport) {
    match report {
        ImportReport::Reading => row(
            ui,
            Level::Information,
            &tr_with("{path}: being read…", &[("path", &path)]),
        ),
        ImportReport::Imported(warnings) => {
            row(ui, Level::Information, path);
            for warning in warnings {
                row(ui, Level::Warning, warning);
            }
        }
        ImportReport::Failed(error) => {
            let text = tr_with("{path}: {error}", &[("path", &path), ("error", error)]);
            row(ui, Level::Error, &text);
        }
    }
}

/// Writes a line with an icon. The whole text is in a tooltip if it is cut.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `level` - How serious it is.
/// * `text` - The text.
fn row(ui: &mut Ui, level: Level, text: &str) {
    let theme = Theme::of(ui);
    let (icon, color) = match level {
        Level::Information => (Icon::File, theme.secondary),
        Level::Warning => (Icon::Warning, theme.warning),
        Level::Error => (Icon::Error, theme.error),
    };
    let space = vec2(ui.available_width(), 25.0);
    let (area, response) = ui.allocate_exact_size(space, Sense::hover());
    icon.paint(ui, area.left_center() + vec2(14.0, 0.0), SMALL, color);
    let inside = area.with_min_x(area.left() + 29.0);
    let font = FontId::proportional(12.0);
    let shown = line_text(ui, inside, text, font, theme.text, Align2::LEFT_CENTER);
    let line = area.with_min_y(area.bottom() - 1.0);
    ui.painter().rect_filled(line, 0.0, theme.thin_line);
    if shown.is_cut {
        response.on_hover_text(text);
    }
}
