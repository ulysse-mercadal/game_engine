//! Opens and saves the scenes of a project.

use crate::Editor;
use crate::dialogs::Dialog;
use crate::disk::{Stamp, stamp};
use crate::menus::Choice;
use crate::project_files::{self, write_inside};
use editor_api::Level;
use editor_api::egui::{Context, ViewportCommand};
use editor_api::ui_kit::{tr, tr_with};
use engine_api::Assets;
use engine_api::ecs::Entity;
use project::{Project, ProjectError, file_name, read_scene};
use std::path::{Path, PathBuf};

/// Extension of the files.
pub const EXTENSION: &str = "scene";
/// Name of a scene that has no file.
pub const UNTITLED: &str = "Untitled";

/// Where the open scene is.
#[derive(Default)]
pub struct SceneFile {
    /// Of the project.
    pub folder: PathBuf,
    /// From the folder of the project. `None` for a scene that was never saved.
    pub path: Option<PathBuf>,
    /// The one that the file had when the scene was last read or written.
    stamp: Option<Stamp>,
    /// Where the next new scene goes, from the folder of the project.
    scenes: PathBuf,
}

impl SceneFile {
    /// A scene that has no file yet.
    ///
    /// # Arguments
    ///
    /// * `project` - The project.
    pub fn new(project: &Project) -> Self {
        let scenes = project.settings.scene.parent();
        Self {
            folder: project.folder.clone(),
            path: None,
            stamp: None,
            scenes: scenes.unwrap_or(Path::new("")).to_owned(),
        }
    }

    /// Whether nobody else wrote the file since it was last read or written.
    pub fn is_as_known(&self) -> bool {
        let path = self.path.as_ref().map(|path| self.folder.join(path));
        self.stamp == path.and_then(|path| stamp(&path))
    }

    /// Where a scene with this name would be saved, from the folder of the project: next to
    /// the open one, or with the first scene of the project if the open one has no file.
    ///
    /// # Arguments
    ///
    /// * `name` - The name.
    pub fn path_for(&self, name: &str) -> PathBuf {
        let folder = self.path.as_deref().and_then(Path::parent);
        let folder = folder.unwrap_or(&self.scenes);
        folder.join(format!("{}.{EXTENSION}", name.trim()))
    }

    /// Whether saving with this name would replace another scene, or what someone else wrote in
    /// the file of this one.
    ///
    /// # Arguments
    ///
    /// * `name` - The name.
    pub fn would_replace(&self, name: &str) -> bool {
        let path = self.path_for(name);
        let is_ours = self.path.as_ref() == Some(&path) && self.is_as_known();
        !is_ours && self.folder.join(path).exists()
    }

    /// Whether this is about to open again the same scene, which someone else wrote meanwhile.
    ///
    /// # Arguments
    ///
    /// * `next` - What comes after the changes are saved or given up.
    pub fn is_replaced(&self, next: &Next) -> bool {
        let is_same = matches!(next, Next::OpenFile(path) if self.path.as_ref() == Some(path));
        is_same && !self.is_as_known()
    }

    /// A name that no scene has there: this one with a number.
    ///
    /// # Arguments
    ///
    /// * `name` - The name to start from.
    fn free_name(&self, name: &str) -> String {
        let names = (2_u64..).map(|number| format!("{name} {number}"));
        let mut free = names.filter(|name| !self.folder.join(self.path_for(name)).exists());
        free.next().unwrap_or_default()
    }

    /// Every scene of the project, from its folder.
    fn all(&self) -> Vec<PathBuf> {
        let mut files = project_files::all(&self.folder);
        files.retain(|path| path.extension().is_some_and(|it| it == EXTENSION));
        files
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

/// Why a text cannot be the name of a scene. `None` if it can.
///
/// # Arguments
///
/// * `name` - The text.
pub fn name_problem(name: &str) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Some(tr("Give the scene a name."));
    }
    let is_refused = |letter: char| letter.is_control() || r#"/\:*?"<>|"#.contains(letter);
    let is_wrong = name.starts_with('.') || name.contains(is_refused);
    is_wrong.then_some(tr(
        "A file name cannot contain / \\ : * ? \" < > |, or start with a dot.",
    ))
}

impl Editor {
    /// What the user reads.
    pub(crate) fn scene_name(&self) -> &str {
        match self.file.path.is_some() {
            true => &self.scene,
            false => tr(&self.scene),
        }
    }

    /// Replaces the scene with one of the project. The plugins that it uses must be
    /// there.
    ///
    /// # Arguments
    ///
    /// * `path` - The scene, from the folder of the project.
    ///
    /// # Errors
    ///
    /// Fails while a game runs, or if the scene cannot be read. The open one stays
    /// then.
    pub fn open_scene(&mut self, path: &Path) -> Result<(), ProjectError> {
        self.check_stopped(path)?;
        self.cancel_actions();
        let full = self.file.folder.join(path);
        let stamp = stamp(&full);
        let scene = read_scene(&full)?;
        let old: Vec<_> = self.world().entities().collect();
        let loaded = self.world_mut().load_scene(&scene);
        loaded.map_err(|error| ProjectError::new(&full, error))?;
        self.start_scene(old, Some(path.to_owned()));
        self.file.stamp = stamp;
        Ok(())
    }

    /// The path of a scene to open, if it is in the project.
    ///
    /// # Arguments
    ///
    /// * `path` - From the folder of the project.
    ///
    /// # Errors
    ///
    /// Fails if it leads elsewhere: the scene would then be saved there.
    pub(crate) fn scene_inside(&self, path: &Path) -> Result<PathBuf, String> {
        let text = path
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        project_files::inside(&self.file.folder, &text)
    }

    /// Opens a scene, or tells the user why it cannot be.
    ///
    /// # Arguments
    ///
    /// * `path` - The scene, from the folder of the project.
    pub(crate) fn open_or_report(&mut self, path: &Path) {
        if let Err(error) = self.open_scene(path) {
            self.report("scene", error.to_string());
        }
    }

    pub(crate) fn new_scene(&mut self) {
        self.cancel_actions();
        let old = self.world().entities().collect();
        self.start_scene(old, None);
    }

    /// Starts the work on another scene.
    ///
    /// # Arguments
    ///
    /// * `old` - The entities of the last one, which go away.
    /// * `path` - The file of the new one. `None` if it has none yet.
    fn start_scene(&mut self, old: Vec<Entity>, path: Option<PathBuf>) {
        self.stop_party();
        self.forget_files();
        for entity in old {
            self.world_mut().despawn(entity);
        }
        self.history = Default::default();
        self.selection = Default::default();
        self.set_path(path);
    }

    /// Gives the open scene a file, and its name.
    ///
    /// # Arguments
    ///
    /// * `path` - The file. `None` if it has none yet.
    fn set_path(&mut self, path: Option<PathBuf>) {
        let name = path.as_deref().map(file_name);
        self.scene = name.unwrap_or_else(|| UNTITLED.to_owned());
        self.file.path = path;
    }

    /// The game changes the scene, which cannot be saved until it is stopped.
    pub(crate) fn can_save(&self) -> bool {
        self.is_changed() && self.game.is_none()
    }

    /// Saves the scene where it is, or asks for a name if it has none or if someone else wrote the
    /// file that is about to be opened again. Refuses while actions are being run.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `next` - What to do once it is saved. `None` for nothing.
    pub(crate) fn save_scene(&mut self, ctx: &Context, next: Option<Next>) {
        if !self.can_change() {
            return;
        }
        let is_replaced = next.as_ref().is_some_and(|it| self.file.is_replaced(it));
        match self.file.path.clone().filter(|_| !is_replaced) {
            Some(path) => self.save_scene_to(ctx, path, next),
            None => self.ask_name(next),
        }
    }

    /// Asks the user for the name of the scene. Another one is proposed if someone else wrote the
    /// file that is about to be opened again. Refuses while actions are being run.
    ///
    /// # Arguments
    ///
    /// * `next` - What to do once it is saved. `None` for nothing.
    pub(crate) fn ask_name(&mut self, next: Option<Next>) {
        if !self.can_change() {
            return;
        }
        let name = self.scene_name();
        let is_replaced = next.as_ref().is_some_and(|it| self.file.is_replaced(it));
        let name = match is_replaced {
            true => self.file.free_name(name),
            false => name.to_owned(),
        };
        self.dialog = Some(Dialog::SaveAs {
            name,
            next,
            error: None,
        });
    }

    /// Saves the scene in a file. If it cannot be, the user can choose another name.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `path` - The scene, from the folder of the project.
    /// * `next` - What to do once it is saved. `None` for nothing.
    pub(crate) fn save_scene_to(&mut self, ctx: &Context, path: PathBuf, next: Option<Next>) {
        if let Err(error) = self.save_to(path.clone()) {
            let name = file_name(&path);
            let error = Some(error.to_string());
            self.dialog = Some(Dialog::SaveAs { name, next, error });
            return;
        }
        if let Some(next) = next {
            self.go_on(ctx, next);
        }
    }

    /// Saves the scene, and before it the files that it may use.
    ///
    /// # Arguments
    ///
    /// * `path` - The scene, from the folder of the project.
    pub(crate) fn save_to(&mut self, path: PathBuf) -> Result<(), ProjectError> {
        self.check_stopped(&path)?;
        if let Some(text) = self.waiting_text() {
            return Err(ProjectError::new(&path, text));
        }
        self.release();
        self.save_files()?;
        let previews = self.hide_previews();
        let written = self.write_scene(&path);
        let computed = written.is_ok().then(|| self.save_computed(&path));
        self.apply_quietly(previews);
        written?;
        self.set_path(Some(path));
        self.history.mark_saved();
        if let Some(Err(error)) = computed {
            let text = tr_with(
                "The scene is saved, but not what games read to start faster: {error}",
                &[("error", &error.to_string())],
            );
            self.messages.add(Level::Warning, "scene", text);
        }
        Ok(())
    }

    /// Refuses while a game runs: it changes the scene, which cannot be saved, nor replaced
    /// by another one, until the game stops.
    ///
    /// # Arguments
    ///
    /// * `path` - The scene.
    fn check_stopped(&self, path: &Path) -> Result<(), ProjectError> {
        match self.game {
            None => Ok(()),
            Some(_) => Err(ProjectError::new(path, tr("Stop the game first."))),
        }
    }

    /// Writes the scene in its file.
    ///
    /// # Arguments
    ///
    /// * `path` - The scene, from the folder of the project.
    fn write_scene(&mut self, path: &Path) -> Result<(), ProjectError> {
        let full = self.file.folder.join(path);
        let scene = self.world_mut().save_scene();
        let scene = scene.map_err(|error| ProjectError::new(&full, error))?;
        let text = serde_json::to_string_pretty(&scene);
        let text = text.map_err(|error| ProjectError::new(&full, error))?;
        let written = write_inside(&self.file.folder, path, (text + "\n").as_bytes());
        written.map_err(|error| ProjectError::new(&full, error))?;
        self.file.stamp = stamp(&full);
        Ok(())
    }

    /// Stops the game, then asks what to do with the changes if there are some.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `next` - What to do after that.
    pub(crate) fn leave_scene(&mut self, ctx: &Context, next: Next) {
        self.cancel_actions();
        self.release();
        self.stop_game();
        match self.is_changed() {
            true => self.dialog = Some(Dialog::Unsaved(next)),
            false => self.go_on(ctx, next),
        }
    }

    /// Reads again what comes from these files, which someone else wrote. If the one of the open
    /// scene is gone, the scene stays and can be saved.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `files` - The files, from the folder of the project.
    pub(crate) fn files_changed(&mut self, ctx: &Context, files: &[String]) {
        if let Some(mut assets) = self.world().resource_mut::<Assets>() {
            assets.files_changed();
        }
        let scene = self.file.path.clone();
        let is_scene = |path: &PathBuf| files.iter().any(|file| Path::new(file) == path);
        let Some(scene) = scene.filter(is_scene) else {
            return;
        };
        match self.file.folder.join(&scene).exists() {
            true => self.leave_scene(ctx, Next::OpenFile(scene)),
            false => self.keep_removed_scene(&scene),
        }
    }

    /// Lets the user save the open scene again, whose file is gone.
    ///
    /// # Arguments
    ///
    /// * `path` - The scene, from the folder of the project.
    fn keep_removed_scene(&mut self, path: &Path) {
        let game = self.game.as_mut();
        let history = game.map_or(&mut self.history, |game| &mut game.history);
        history.mark_unsaved();
        let text = tr_with(
            "The file {file} was removed: save the scene to keep it.",
            &[("file", &project_files::shown(path))],
        );
        self.messages.add(Level::Warning, "scene", text);
    }

    /// Leaves the scene. The changes are lost if they are not saved.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `next` - Where to go.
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

    /// Asks what to do with the changes when the user closes the window, and gives up the
    /// actions that are being run. Its button closes it without asking otherwise.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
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
            self.leave_scene(ctx, Next::Quit);
        }
    }
}
