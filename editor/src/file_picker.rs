//! Shows the window of the system where the user chooses files.

use editor_api::egui::Context;
use editor_api::ui_kit::tr;
use editor_api::{FilePicker, FileQuestion};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use rfd::{AsyncFileDialog, FileHandle};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// The window that is open now, if there is one.
#[derive(Default)]
pub struct SystemPicker {
    open: Option<OpenPicker>,
}

struct OpenPicker {
    id: &'static str,
    chosen: Receiver<Vec<PathBuf>>,
}

impl SystemPicker {
    /// Opens the window that a panel asked for, and gives the answer of the user. To
    /// call at each frame.
    ///
    /// If it could not even open, the answer is no file.
    ///
    /// # Arguments
    ///
    /// * `files` - What panels ask, which gets the answers.
    /// * `ctx` - The window of the editor.
    /// * `parent` - The window that it goes in front of.
    pub fn update(
        &mut self,
        files: &mut FilePicker,
        ctx: &Context,
        parent: &(impl HasWindowHandle + HasDisplayHandle),
    ) {
        if let Some(open) = &self.open {
            let chosen = match open.chosen.try_recv() {
                Ok(chosen) => chosen,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Vec::new(),
            };
            files.answer(open.id, chosen);
            self.open = None;
        }
        if let Some(question) = files.take_question() {
            self.open = Some(OpenPicker::new(question, ctx.clone(), parent));
        }
    }
}

impl OpenPicker {
    /// Opens the window of the system that chooses files.
    ///
    /// Some systems only let the main thread open it, but any thread can wait for the
    /// answer.
    ///
    /// The editor may be closed before the user answers: the answer is lost then.
    ///
    /// # Arguments
    ///
    /// * `question` - What a panel asked for.
    /// * `ctx` - The window of the editor.
    /// * `parent` - The window that it goes in front of.
    fn new(
        question: FileQuestion,
        ctx: Context,
        parent: &(impl HasWindowHandle + HasDisplayHandle),
    ) -> Self {
        let mut dialog = AsyncFileDialog::new()
            .set_title(question.title)
            .set_parent(parent);
        if !question.extensions.is_empty() {
            dialog = dialog.add_filter(tr("Files"), &both_cases(&question.extensions));
        }
        let answer = dialog.pick_files();
        let (send, chosen) = channel();
        std::thread::spawn(move || {
            let files = pollster::block_on(answer).unwrap_or_default();
            let paths = files.iter().map(FileHandle::path).map(Path::to_owned);
            _ = send.send(paths.collect());
            ctx.request_repaint();
        });
        Self {
            id: question.id,
            chosen,
        }
    }
}

/// The extensions as the system must look for them. Linux does not find `A.PNG` when it
/// is asked for `png`.
///
/// # Arguments
///
/// * `extensions` - The extensions, in lowercase.
fn both_cases(extensions: &[String]) -> Vec<String> {
    let upper = extensions.iter().map(|it| it.to_uppercase());
    extensions.iter().cloned().chain(upper).collect()
}
