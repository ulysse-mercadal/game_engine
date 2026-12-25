//! Brings files from the disk in the project.

use crate::plan::{FileCopy, Plan, copy_all, replaced, shown};
use asset_editor_types::{AssetFiles, kinds, related};
use editor_api::egui::{Align, Context, Frame, Id, Layout, Modal, RichText, ScrollArea, Ui, vec2};
use editor_api::ui_kit::{Button, ButtonKind, Theme, semibold, size, tr, tr_with};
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
    /// Finds the files that would be replaced.
    Checking(Vec<FileCopy>, Work<Vec<String>>),
    /// The user decides about them.
    Asking {
        copies: Vec<FileCopy>,
        replaced: Vec<String>,
    },
    Copying(Vec<FileCopy>, Work<()>),
}

/// What another thread does, since files can be large.
pub struct Work<T>(Arc<OnceLock<Result<T, String>>>);

impl<T: Send + Sync + 'static> Work<T> {
    fn start(ctx: &Context, run: impl FnOnce() -> Result<T, String> + Send + 'static) -> Self {
        let result = Arc::new(OnceLock::new());
        let (filled, ctx) = (result.clone(), ctx.clone());
        std::thread::spawn(move || {
            _ = filled.set(run());
            ctx.request_repaint();
        });
        Self(result)
    }

    /// `None` until it is done.
    fn result(&self) -> Option<&Result<T, String>> {
        self.0.get()
    }
}

/// Opens the window of the system to choose files.
pub fn ask(ctx: &mut PanelContext) {
    let kinds = kinds(ctx.extensions, ctx.world).into_iter();
    ctx.files.ask(FileQuestion {
        id: QUESTION,
        title: tr("Import files").to_owned(),
        extensions: kinds.flat_map(|kind| kind.extensions).collect(),
    });
}

impl Import {
    /// Goes on with the import, and starts one when the user chose files or dropped some
    /// on the window. They go in `folder`, a folder of `assets`.
    pub fn update(&mut self, ui: &Ui, ctx: &mut PanelContext, assets: &Path, folder: &str) {
        *self = match std::mem::take(self) {
            // Files wait until the ones before are copied.
            Self::Idle => {
                let mut files = ctx.files.take_answer(QUESTION).unwrap_or_default();
                files.append(&mut ctx.files.take_dropped());
                start(ui, ctx, &files, assets, folder)
            }
            Self::Checking(copies, work) => match work.result() {
                Some(Ok(replaced)) if replaced.is_empty() => copy(ui, copies, assets),
                Some(Ok(replaced)) => {
                    let replaced = replaced.clone();
                    Self::Asking { copies, replaced }
                }
                Some(Err(error)) => fail(ctx, error),
                None => Self::Checking(copies, work),
            },
            Self::Asking { copies, replaced } => match confirm(ui, &replaced) {
                Some(true) => copy(ui, copies, assets),
                Some(false) => Self::Idle,
                None => Self::Asking { copies, replaced },
            },
            Self::Copying(copies, work) => match work.result() {
                Some(result) => finish(ctx, &copies, result),
                None => Self::Copying(copies, work),
            },
        };
    }
}

fn start(
    ui: &Ui,
    ctx: &mut PanelContext,
    files: &[PathBuf],
    assets: &Path,
    folder: &str,
) -> Import {
    if files.is_empty() {
        return Import::Idle;
    }
    let related = |file: &Path| related(ctx.extensions, ctx.world, file);
    let Plan { copies, problems } = Plan::new(files, assets, folder, related);
    let is_there = copies.is_empty() && problems.is_empty();
    for problem in problems {
        ctx.messages.add(Level::Warning, "assets", problem);
    }
    if is_there {
        let text = tr("These files are already in the project.");
        ctx.messages.add(Level::Information, "assets", text);
    }
    if copies.is_empty() {
        return Import::Idle;
    }
    let (checked, assets) = (copies.clone(), assets.to_owned());
    let work = Work::start(ui.ctx(), move || replaced(&checked, &assets));
    Import::Checking(copies, work)
}

fn copy(ui: &Ui, copies: Vec<FileCopy>, assets: &Path) -> Import {
    let (copied, assets) = (copies.clone(), assets.to_owned());
    let work = Work::start(ui.ctx(), move || copy_all(&copied, &assets));
    Import::Copying(copies, work)
}

fn finish(ctx: &mut PanelContext, copies: &[FileCopy], result: &Result<(), String>) -> Import {
    ctx.session.get_or_default::<AssetFiles>().refresh();
    // Even after an error, since some may be there.
    let paths = copies.iter().map(|copy| shown(&copy.to));
    ctx.commands.files_changed(paths);
    if let Err(error) = result {
        return fail(ctx, error);
    }
    let text = match copies.len() {
        1 => tr("One file imported").to_owned(),
        count => tr_with("{count} files imported", &[("count", &count)]),
    };
    ctx.messages.add(Level::Information, "assets", text);
    Import::Idle
}

fn fail(ctx: &mut PanelContext, error: &str) -> Import {
    let text = tr_with("The import stopped. {error}", &[("error", &error)]);
    ctx.messages.add(Level::Error, "assets", text);
    Import::Idle
}

/// Asks whether to replace files. `None` until the user answers.
fn confirm(ui: &Ui, replaced: &[String]) -> Option<bool> {
    let frame = Frame::popup(ui.style()).inner_margin(16.0);
    let modal = Modal::new(Id::unique("asset import")).frame(frame);
    let modal = modal.show(ui.ctx(), |ui| {
        ui.set_width(WIDTH);
        ui.label(RichText::new(tr("Replace these files?")).font(semibold(13.0)));
        let secondary = Theme::of(ui).secondary;
        let help = tr("They are already in the project, with different content.");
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
            let replace = Button::new(tr("Replace")).kind(ButtonKind::Risky).show(ui);
            let cancel = Button::new(tr("Cancel")).show(ui);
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
