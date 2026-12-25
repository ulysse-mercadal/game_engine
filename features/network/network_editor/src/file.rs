//! The script of the scene, on the disk. Another program can change it at any time.

use crate::actions::WriteProtocol;
use editor_api::WorldView;
use editor_api::ui_kit::{tr, tr_with};
use engine_api::ecs::World;
use engine_api::{Assets, Batch, Command, CommandError, Spawn};
use network_script_types::Script;
use network_types::{NetworkError, NetworkGame, ScriptFile, Stamp};
use scene_types::Name;
use std::path::PathBuf;

/// What a new project starts from.
const NEW_SCRIPT: &str = include_str!("new.lua");
const NEW_PATH: &str = "network/game";

/// The script that the scene uses, read again each time it changes.
pub struct SceneScript {
    /// From the folder of the assets.
    pub path: String,
    /// The one of the assets.
    pub folder: PathBuf,
    stamp: Option<Stamp>,
    /// `None` if there is no file.
    pub text: Option<String>,
    /// The same as blocks, or why it is not Lua. With the line, as `2: ...`.
    pub script: Result<Script, String>,
}

impl Default for SceneScript {
    fn default() -> Self {
        Self {
            path: String::new(),
            folder: PathBuf::new(),
            stamp: None,
            text: None,
            script: Err(String::new()),
        }
    }
}

impl SceneScript {
    /// Whether the scene has one, without reading it.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    pub fn is_in(world: WorldView) -> bool {
        let games = world.query::<&NetworkGame>();
        let has_script = games.iter().any(|game| !game.script.is_empty());
        has_script && world.resource::<Assets>().is_some()
    }

    /// Reads the script of the scene again, if it changed. Returns whether the scene
    /// has one.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    pub fn refresh(&mut self, world: WorldView) -> bool {
        let games = world.query::<&NetworkGame>();
        let path = games.iter().map(|game| game.script.clone());
        let path = path.into_iter().find(|path| !path.is_empty());
        let (Some(path), Some(assets)) = (path, world.resource::<Assets>()) else {
            return false;
        };
        let file = ScriptFile::new(&assets.folder, &path);
        let stamp = file.as_ref().ok().and_then(ScriptFile::stamp);
        let is_known = self.path == path && self.folder == assets.folder && self.stamp == stamp;
        if is_known && stamp.is_some() {
            return true;
        }
        let text = file.and_then(|file| file.read());
        let (text, script) = match text {
            Ok(text) => {
                let script = Script::parse(&*text).map_err(|error| error.to_string());
                (Some(text), script)
            }
            Err(error) => (None, Err(error.to_string())),
        };
        self.folder.clone_from(&assets.folder);
        (self.path, self.stamp) = (path, stamp);
        (self.text, self.script) = (text, script);
        true
    }

    /// What writes another text, unless the file changed meanwhile.
    ///
    /// # Arguments
    ///
    /// * `text` - The new text.
    pub fn write(&self, text: String) -> WriteProtocol {
        WriteProtocol {
            script: Some(self.path.clone()),
            text,
            expected: Some(self.text.clone().unwrap_or_default()),
        }
    }
}

/// Writes a script, or removes it.
#[derive(Clone)]
pub struct WriteScript {
    path: String,
    /// What must be there, not to lose the work of another program. `None` for no file.
    expected: Option<String>,
    text: Option<String>,
}

impl WriteScript {
    /// What writes a file.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the assets.
    /// * `expected` - What the user saw in it. `None` if it must not exist.
    /// * `text` - The new text.
    pub fn new(path: String, expected: Option<String>, text: String) -> Self {
        Self {
            path,
            expected,
            text: Some(text),
        }
    }
}

impl Command for WriteScript {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let wrong = |error: NetworkError| CommandError::new(error.to_string());
        let folder = world.resource::<Assets>().map(|it| it.folder.clone());
        let folder = folder.ok_or_else(|| CommandError::new(tr("There is no project")))?;
        let file = ScriptFile::new(&folder, &self.path).map_err(wrong)?;
        let there = match file.path().exists() {
            true => Some(file.read().map_err(wrong)?),
            false => None,
        };
        if there != self.expected {
            let path = [("path", &self.path as _)];
            let text = tr_with("“{path}” was changed by another program", &path);
            return Err(CommandError::new(text));
        }
        match &self.text {
            Some(text) => file.write(text).map_err(wrong)?,
            None => {
                let removed = std::fs::remove_file(file.path());
                removed.map_err(|error| CommandError::new(error.to_string()))?;
            }
        }
        Ok(Box::new(Self {
            path: self.path,
            expected: self.text,
            text: there,
        }))
    }
}

/// What adds a network game to the scene, with a new script. Also returns the path of
/// the script. `None` if the scene has no folder for its assets.
///
/// # Arguments
///
/// * `world` - The scene.
pub fn new_game(world: WorldView) -> Option<(String, Batch)> {
    let folder = world.resource::<Assets>()?.folder.clone();
    let numbered = (2..).map(|number| format!("{NEW_PATH}_{number}.lua"));
    let mut paths = std::iter::once(format!("{NEW_PATH}.lua")).chain(numbered);
    let path = paths.find(|path| !folder.join(path).exists())?;
    let script = WriteScript {
        path: path.clone(),
        expected: None,
        text: Some(NEW_SCRIPT.to_owned()),
    };
    let game = Spawn::default()
        .with(&Name(tr("Network").to_owned()))
        .with(&NetworkGame {
            script: path.clone(),
        });
    Some((path, Batch(vec![Box::new(script), Box::new(game)])))
}
