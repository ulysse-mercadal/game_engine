//! Brings files from the disk in the project.

use crate::plan::{FileCopy, copy_all, plan, replaced};
use asset_editor_types::{AssetFiles, kinds, related};
use editor_api::egui::{Align, Frame, Id, Layout, Modal, RichText, ScrollArea, Ui, vec2};
use editor_api::ui_kit::{Button, ButtonKind, Theme, semibold, size};
use editor_api::{FileQuestion, Level, PanelContext};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

const QUESTION: &str = "asset.import";
const WIDTH: f32 = 380.0;

/// Where an import is.
#[derive(Default)]
pub enum Import {
    #[default]
    Idle,
    /// The user decides about the files that would be replaced.
    Asking {
        copies: Vec<FileCopy>,
        replaced: Vec<String>,
    },
    /// Another thread copies this many files, which can be large.
    Copying(usize, Arc<OnceLock<Result<(), String>>>),
}

/// Opens the window of the system to choose files.
pub fn ask(ctx: &mut PanelContext) {
    let kinds = kinds(ctx.extensions, ctx.world).into_iter();
    ctx.files.ask(FileQuestion {
        id: QUESTION,
        title: "Importer des fichiers".to_owned(),
        extensions: kinds.flat_map(|kind| kind.extensions).collect(),
    });
}

impl Import {
    /// Goes on with the import, and starts one when the user chose files or dropped some
    /// on the window. They go in `folder`, a folder of `assets`.
    pub fn update(&mut self, ui: &Ui, ctx: &mut PanelContext, assets: &Path, folder: &str) {
        match std::mem::take(self) {
            Self::Idle => {
                let files = files_to_import(ui, ctx);
                if !files.is_empty() {
                    self.start(ui, ctx, &files, assets, folder);
                }
            }
            Self::Asking { copies, replaced } => match confirm(ui, &replaced) {
                Some(true) => self.copy(ui, copies),
                Some(false) => {}
                None => *self = Self::Asking { copies, replaced },
            },
            Self::Copying(count, result) => match result.get() {
                Some(result) => finish(ctx, count, result),
                None => *self = Self::Copying(count, result),
            },
        }
    }

    fn start(
        &mut self,
        ui: &Ui,
        ctx: &mut PanelContext,
        files: &[PathBuf],
        assets: &Path,
        folder: &str,
    ) {
        let related = |file: &Path| related(ctx.extensions, ctx.world, file);
        let copies = match plan(files, assets, folder, related) {
            Ok(copies) => copies,
            Err(error) => return ctx.messages.add(Level::Error, "assets", error),
        };
        let replaced = replaced(&copies).into_iter().map(|copy| {
            let inside = copy.to.strip_prefix(assets).unwrap_or(&copy.to);
            inside.display().to_string()
        });
        let replaced: Vec<_> = replaced.collect();
        match (copies.is_empty(), replaced.is_empty()) {
            (true, _) => {
                let text = "Ces fichiers sont déjà dans le projet.";
                ctx.messages.add(Level::Information, "assets", text);
            }
            (false, true) => self.copy(ui, copies),
            (false, false) => *self = Self::Asking { copies, replaced },
        }
    }

    fn copy(&mut self, ui: &Ui, copies: Vec<FileCopy>) {
        let result = Arc::new(OnceLock::new());
        *self = Self::Copying(copies.len(), result.clone());
        let ctx = ui.ctx().clone();
        std::thread::spawn(move || {
            _ = result.set(copy_all(&copies));
            ctx.request_repaint();
        });
    }
}

fn files_to_import(ui: &Ui, ctx: &mut PanelContext) -> Vec<PathBuf> {
    let chosen = ctx.files.take_answer(QUESTION).unwrap_or_default();
    let dropped = ui.input(|input| input.raw.dropped_files.clone());
    let dropped = dropped.into_iter().map(|file| file.path().to_owned());
    chosen.into_iter().chain(dropped).collect()
}

fn finish(ctx: &mut PanelContext, count: usize, result: &Result<(), String>) {
    ctx.session.get_or_default::<AssetFiles>().refresh();
    match result {
        Ok(()) => {
            let text = match count {
                1 => "Un fichier importé".to_owned(),
                _ => format!("{count} fichiers importés"),
            };
            ctx.messages.add(Level::Information, "assets", text);
        }
        Err(error) => {
            let text = format!("L'import s'est arrêté. {error}");
            ctx.messages.add(Level::Error, "assets", text);
        }
    }
}

/// Asks whether to replace files. `None` until the user answers.
fn confirm(ui: &Ui, replaced: &[String]) -> Option<bool> {
    let frame = Frame::popup(ui.style()).inner_margin(16.0);
    let modal = Modal::new(Id::unique("asset import")).frame(frame);
    let modal = modal.show(ui.ctx(), |ui| {
        ui.set_width(WIDTH);
        ui.label(RichText::new("Remplacer ces fichiers ?").font(semibold(13.0)));
        let secondary = Theme::of(ui).secondary;
        let help = "Ils sont déjà dans le projet, avec un autre contenu.";
        ui.label(RichText::new(help).color(secondary));
        ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
            for path in replaced {
                ui.label(RichText::new(path).monospace());
            }
        });
        ui.add_space(6.0);
        let space = vec2(ui.available_width(), size::FIELD);
        let layout = Layout::right_to_left(Align::Center);
        ui.allocate_ui_with_layout(space, layout, |ui| {
            let replace = Button::new("Remplacer").kind(ButtonKind::Risky).show(ui);
            let cancel = Button::new("Annuler").show(ui);
            match (replace.clicked(), cancel.clicked()) {
                (true, _) => Some(true),
                (_, true) => Some(false),
                _ => None,
            }
        })
        .inner
    });
    modal.inner.or(modal.should_close().then_some(false))
}
