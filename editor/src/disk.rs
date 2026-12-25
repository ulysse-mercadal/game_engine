//! Finds the files of the project that other programs changed.

use crate::Editor;
use crate::project_files::{all, shown};
use editor_api::egui::Context;
use engine_api::{Task, Tasks};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What changes when a file is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    size: u64,
    modified: Option<SystemTime>,
}

type Stamps = BTreeMap<PathBuf, Stamp>;

/// The files of the project, listed when the user leaves the window and when they come back.
///
/// They are not followed all the time, since the user goes to another program to change them.
#[derive(Default)]
pub struct Disk {
    is_away: bool,
    /// The last list that is done.
    known: Option<Stamps>,
    /// The lists being made, the oldest first.
    lists: VecDeque<List>,
}

struct List {
    task: Task<Stamps>,
    /// Whether the user came back, or left.
    is_back: bool,
}

/// The stamp of a file. `None` if it is not there.
///
/// # Arguments
///
/// * `path` - The file.
pub fn stamp(path: &Path) -> Option<Stamp> {
    let about = path.metadata().ok()?;
    Some(Stamp {
        size: about.len(),
        modified: about.modified().ok(),
    })
}

impl Disk {
    /// The files that changed while the user was away, once this is known.
    ///
    /// # Arguments
    ///
    /// * `folder` - The one of the project.
    /// * `is_away` - Whether the user is in another window.
    /// * `tasks` - What lists the files.
    fn follow(&mut self, folder: &Path, is_away: bool, tasks: &Tasks) -> Vec<String> {
        let has_moved = std::mem::replace(&mut self.is_away, is_away) != is_away;
        if has_moved {
            let folder = folder.to_owned();
            self.lists.push_back(List {
                task: tasks.start(move || stamps(&folder)),
                is_back: !is_away,
            });
        }
        let mut found = Vec::new();
        while let Some(list) = self.lists.front() {
            let Some(stamps) = list.task.take() else {
                break;
            };
            let is_back = list.is_back;
            self.lists.pop_front();
            let stamps = stamps.ok();
            if let (true, Some(old), Some(new)) = (is_back, &self.known, &stamps) {
                found.extend(changes(old, new));
            }
            self.known = stamps;
        }
        found
    }
}

/// The stamp of every file of a project.
///
/// # Arguments
///
/// * `project` - The folder of the project.
fn stamps(project: &Path) -> Stamps {
    let files = all(project).into_iter();
    let stamps = files.filter_map(|path| Some((stamp(&project.join(&path))?, path)));
    stamps.map(|(stamp, path)| (path, stamp)).collect()
}

/// The files that were added, replaced or removed.
///
/// # Arguments
///
/// * `old` - What was there.
/// * `new` - What is there now.
fn changes(old: &Stamps, new: &Stamps) -> Vec<String> {
    let written = new.iter().filter(|(path, it)| old.get(*path) != Some(it));
    let removed = old.iter().filter(|(path, _)| !new.contains_key(*path));
    written
        .chain(removed)
        .map(|(path, _)| shown(path))
        .collect()
}

impl Editor {
    /// Reads again what other programs changed while the user was in their windows.
    ///
    /// The open scene is only read again if it is not the one that was last read or written here.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub(crate) fn follow_disk(&mut self, ctx: &Context) {
        let is_away = !ctx.input(|input| input.focused);
        let Some(tasks) = self.world().resource::<Tasks>().map(|it| it.clone()) else {
            return;
        };
        let mut files = self.disk.follow(&self.file.folder, is_away, &tasks);
        if !files.is_empty() && self.file.is_as_known() {
            let scene = self.file.path.as_deref().map(shown);
            files.retain(|file| Some(file) != scene.as_ref());
        }
        if !files.is_empty() {
            self.files_changed(ctx, &files);
            ctx.request_repaint();
        }
    }
}
