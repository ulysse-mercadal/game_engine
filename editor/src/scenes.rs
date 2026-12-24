//! Opens and saves the scenes of a project.

use crate::Editor;
use crate::dialogs::Dialog;
use crate::menus::Choice;
use editor_api::egui::{Context, ViewportCommand};
use engine_api::Assets;
use engine_api::ecs::Entity;
use project::{Project, ProjectError, file_name, read_scene};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Extension of the files.
const EXTENSION: &str = "scene";
/// Name of a scene that has no file.
pub const UNTITLED: &str = "Sans titre";

/// Where the open scene is.
#[derive(Default)]
pub struct SceneFile {
    /// Of the project.
    folder: PathBuf,
    /// From the folder of the project. `None` for a scene that was never saved.
    path: Option<PathBuf>,
    /// Where the next new scene goes, from the folder of the project.
    scenes: PathBuf,
}

impl SceneFile {
    pub fn new(project: &Project) -> Self {
        let scenes = project.settings.scene.parent();
        Self {
            folder: project.folder.clone(),
            path: None,
            scenes: scenes.unwrap_or(Path::new("")).to_owned(),
        }
    }

    /// Where a scene with this name would be saved, next to the open one.
    pub fn path_for(&self, name: &str) -> PathBuf {
        let folder = self.path.as_deref().and_then(Path::parent);
        let folder = folder.unwrap_or(&self.scenes);
        folder.join(format!("{}.{EXTENSION}", name.trim()))
    }

    /// Whether saving with this name would replace another scene.
    pub fn would_replace(&self, name: &str) -> bool {
        let path = self.path_for(name);
        self.path.as_ref() != Some(&path) && self.folder.join(path).exists()
    }

    /// Every scene of the project, from its folder.
    fn all(&self) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut folders = vec![PathBuf::new()];
        while let Some(folder) = folders.pop() {
            let entries = std::fs::read_dir(self.folder.join(&folder));
            for entry in entries.into_iter().flatten().flatten() {
                let path = folder.join(entry.file_name());
                let is_hidden = entry.file_name().to_string_lossy().starts_with('.');
                // Links are not followed, since they can lead back here.
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() && !is_hidden => folders.push(path),
                    Ok(_) if path.extension().is_some_and(|it| it == EXTENSION) => found.push(path),
                    _ => {}
                }
            }
        }
        found.sort();
        found
    }
}

/// What to do once the changes are saved or given up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    New,
    /// Asks which scene to open.
    Open,
    /// Opens this one.
    OpenFile(PathBuf),
    Quit,
}

/// Why this text cannot be the name of a scene.
pub fn name_problem(name: &str) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Some("Donnez un nom à la scène.");
    }
    let is_refused = |letter: char| letter.is_control() || r#"/\:*?"<>|"#.contains(letter);
    let is_wrong = name.starts_with('.') || name.contains(is_refused);
    is_wrong.then_some(
        "Un nom de fichier ne peut pas contenir / \\ : * ? \" < > |, ni commencer par un point.",
    )
}

impl Editor {
    /// Replaces the scene with one of the project. `path` starts from its folder. The open
    /// scene stays on error. The plugins that the new one uses must be there.
    pub fn open_scene(&mut self, path: &Path) -> Result<(), ProjectError> {
        let full = self.file.folder.join(path);
        let scene = read_scene(&full)?;
        let old: Vec<_> = self.world().entities().collect();
        let loaded = self.world_mut().load_scene(&scene);
        loaded.map_err(|error| ProjectError::new(&full, error))?;
        self.start_scene(old, Some(path.to_owned()));
        Ok(())
    }

    pub(crate) fn open_or_report(&mut self, path: &Path) {
        if let Err(error) = self.open_scene(path) {
            self.report("scène", error.to_string());
        }
    }

    fn new_scene(&mut self) {
        let old = self.world().entities().collect();
        self.start_scene(old, None);
    }

    /// Forgets the scene that these entities are from.
    fn start_scene(&mut self, old: Vec<Entity>, path: Option<PathBuf>) {
        for entity in old {
            self.world_mut().despawn(entity);
        }
        self.history = Default::default();
        self.selection = Default::default();
        self.set_path(path);
    }

    fn set_path(&mut self, path: Option<PathBuf>) {
        let name = path.as_deref().map(file_name);
        self.scene = name.unwrap_or_else(|| UNTITLED.to_owned());
        self.file.path = path;
    }

    /// The game changes the scene, which cannot be saved until it is stopped.
    pub(crate) fn can_save(&self) -> bool {
        self.is_changed() && self.game.is_none()
    }

    /// Saves the scene where it is, or asks for a name if it has none. `next` is done
    /// after that.
    pub(crate) fn save_scene(&mut self, ctx: &Context, next: Option<Next>) {
        match self.file.path.clone() {
            Some(path) => self.save_scene_to(ctx, path, next),
            None => self.ask_name(next),
        }
    }

    pub(crate) fn ask_name(&mut self, next: Option<Next>) {
        let name = self.scene.clone();
        self.dialog = Some(Dialog::SaveAs {
            name,
            next,
            error: None,
        });
    }

    pub(crate) fn save_scene_to(&mut self, ctx: &Context, path: PathBuf, next: Option<Next>) {
        if let Err(error) = self.write_scene(&path) {
            let name = file_name(&path);
            let error = Some(error.to_string());
            self.dialog = Some(Dialog::SaveAs { name, next, error });
            return;
        }
        self.set_path(Some(path));
        self.history.mark_saved();
        if let Some(next) = next {
            self.go_on(ctx, next);
        }
    }

    fn write_scene(&mut self, path: &Path) -> Result<(), ProjectError> {
        let full = self.file.folder.join(path);
        let scene = self.world_mut().save_scene();
        let scene = scene.map_err(|error| ProjectError::new(&full, error))?;
        let text = serde_json::to_string_pretty(&scene);
        let text = text.map_err(|error| ProjectError::new(&full, error))?;
        write_whole(&full, &(text + "\n")).map_err(|error| ProjectError::new(&full, error))
    }

    /// Stops the game, then asks what to do with the changes if there are some.
    pub(crate) fn leave_scene(&mut self, ctx: &Context, next: Next) {
        self.stop_game();
        match self.is_changed() {
            true => self.dialog = Some(Dialog::Unsaved(next)),
            false => self.go_on(ctx, next),
        }
    }

    /// Reads again what comes from these files, which someone else wrote.
    pub(crate) fn files_changed(&mut self, ctx: &Context, files: &[String]) {
        if let Some(mut assets) = self.world().resource_mut::<Assets>() {
            assets.files_changed();
        }
        let scene = self.file.path.clone();
        let is_scene = |path: &PathBuf| files.iter().any(|file| Path::new(file) == path);
        if let Some(scene) = scene.filter(is_scene) {
            self.leave_scene(ctx, Next::OpenFile(scene));
        }
    }

    /// The changes are lost if they are not saved.
    pub(crate) fn go_on(&mut self, ctx: &Context, next: Next) {
        match next {
            Next::New => self.new_scene(),
            Next::Open => self.dialog = Some(Dialog::Open(self.file.all())),
            Next::OpenFile(path) => self.open_or_report(&path),
            Next::Quit => {
                self.history.mark_saved();
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// The button of the window closes it without asking.
    pub(crate) fn keep_changes(&mut self, ctx: &Context) {
        let is_closing = ctx.input(|input| input.viewport().close_requested());
        if !is_closing {
            return;
        }
        if ctx.text_edit_focused() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.choose_after_text(ctx, Choice::Quit);
        } else if self.is_changed() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.stop_game();
            self.dialog = Some(Dialog::Unsaved(Next::Quit));
        }
    }
}

/// Never leaves a file that is only written in part.
fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut draft = path.as_os_str().to_owned();
    draft.push(".tmp");
    let write = || {
        let mut file = File::create(&draft)?;
        file.write_all(text.as_bytes())?;
        // On the disk before the name, or a power cut could leave an empty file.
        file.sync_all()?;
        std::fs::rename(&draft, path)
    };
    write().inspect_err(|_| _ = std::fs::remove_file(&draft))
}
