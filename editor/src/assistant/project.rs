use super::{has, some_or};
use crate::Editor;
use crate::project_files::{all, inside, shown, write_inside};
use crate::scenes::EXTENSION;
use ai_link::OnUnsaved;
use editor_api::egui::Context;
use engine::PluginState;
use serde_json::json;
use std::fmt::Display;

/// The largest text that an AI can read, in bytes.
const LARGEST: u64 = 1024 * 1024;

impl Editor {
    /// What is open in the editor, and what the user is doing.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub(super) fn describe(&mut self, ctx: &Context) -> String {
        let folder = self.file.folder.canonicalize();
        let folder = folder.unwrap_or_else(|_| self.file.folder.clone());
        let plugins = self.engine.plugins().map(|plugin| {
            let state = match plugin.state {
                PluginState::Active => "running".to_owned(),
                PluginState::Waiting(missing) => format!("waits for {}", missing.join(", ")),
                PluginState::Failed(why) => format!("stopped: {why}"),
            };
            (plugin.manifest.id.to_owned(), state.into())
        });
        let plugins = plugins.collect::<serde_json::Map<_, _>>();
        let window = ctx.content_rect().size();
        let description = json!({
            "project": folder,
            "scene": self.file.path.as_deref().map(shown),
            "has unsaved changes": self.is_changed(),
            "objects": self.world().entity_count(),
            "selected": self.selection.entities(),
            "game": format!("{:?}", self.game_state()).to_lowercase(),
            "a dialog is open": self.dialog.is_some(),
            "workspace": self.workspace().id,
            "window": [window.x, window.y],
            "plugins": plugins,
        });
        format!("{description:#}")
    }

    /// Opens a scene, or a new one.
    ///
    /// # Arguments
    ///
    /// * `path` - The scene, from the folder of the project. `None` for a new one.
    /// * `unsaved` - What to do with the changes that are not saved.
    pub(super) fn replace_scene(
        &mut self,
        path: Option<&str>,
        unsaved: OnUnsaved,
    ) -> Result<String, String> {
        let path = path
            .map(|path| inside(&self.file.folder, path))
            .transpose()?;
        if self.is_changed() {
            match unsaved {
                OnUnsaved::Refuse => {
                    return Err(
                        "the scene has changes that are not saved: say what to do with \
                                them in `unsaved`"
                            .to_owned(),
                    );
                }
                OnUnsaved::Save => _ = self.save_for_ai(None, false)?,
                OnUnsaved::Discard => {}
            }
        }
        self.stop_game();
        self.dialog = None;
        match path {
            Some(path) => self.open_scene(&path).map_err(to_text)?,
            None => self.new_scene(),
        }
        Ok("done".to_owned())
    }

    /// Saves the scene.
    ///
    /// # Arguments
    ///
    /// * `path` - Where to save it, from the folder of the project. `None` for its own
    ///   file.
    /// * `replace` - Whether it can replace another scene, or what another program wrote in
    ///   this one.
    pub(super) fn save_for_ai(
        &mut self,
        path: Option<&str>,
        replace: bool,
    ) -> Result<String, String> {
        if self.game.is_some() {
            return Err("the game changes the scene: stop it first".to_owned());
        }
        let path = match path {
            Some(path) => inside(&self.file.folder, path)?,
            None => {
                let path = self.file.path.clone();
                path.ok_or("the scene has no file yet: give a `path`")?
            }
        };
        if path.extension().is_none_or(|it| it != EXTENSION) {
            return Err(format!("the name of a scene ends with `.{EXTENSION}`"));
        }
        let is_ours = self.file.path.as_ref() == Some(&path) && self.file.is_as_known();
        if !is_ours && !replace && self.file.folder.join(&path).exists() {
            return Err(
                "another scene is there, or another program changed this one: choose \
                        another name, or set `replace` in save_scene for it to be lost"
                    .to_owned(),
            );
        }
        let text = format!("saved in {}", shown(&path));
        self.save_to(path).map_err(to_text)?;
        Ok(text)
    }

    /// The files of the project, one on each line.
    ///
    /// # Arguments
    ///
    /// * `search` - A text that they must have. `None` for all of them.
    pub(super) fn list_files(&self, search: Option<&str>) -> String {
        let files = all(&self.file.folder);
        let files = files.iter().map(|path| shown(path));
        let files = files.filter(|path| has(path, search));
        some_or(files.map(|path| path + "\n").collect(), "no file")
    }

    /// The text of a file of the project.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    pub(super) fn read_file(&self, path: &str) -> Result<String, String> {
        let full = self.file.folder.join(inside(&self.file.folder, path)?);
        let size = full.metadata().map_err(to_text)?.len();
        if size > LARGEST {
            return Err(format!("`{path}` is too large to read: {size} bytes"));
        }
        std::fs::read_to_string(full).map_err(to_text)
    }

    /// Writes a file of the project. If it is the scene that is open, this scene must not
    /// have changes that are not saved, since they would be lost.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `path` - The file, from the folder of the project.
    /// * `content` - The new text.
    pub(super) fn write_file(
        &mut self,
        ctx: &Context,
        path: &str,
        content: &str,
    ) -> Result<String, String> {
        let inside = inside(&self.file.folder, path)?;
        if self.is_changed() && self.file.path.as_ref() == Some(&inside) {
            return Err(
                "this scene is open, with changes that are not saved: save it first, or \
                        use change_scene"
                    .to_owned(),
            );
        }
        write_inside(&self.file.folder, &inside, content.as_bytes()).map_err(to_text)?;
        self.files_changed(ctx, &[shown(&inside)]);
        Ok("written".to_owned())
    }
}

/// What went wrong, for an AI.
///
/// # Arguments
///
/// * `error` - The error.
fn to_text(error: impl Display) -> String {
    error.to_string()
}
