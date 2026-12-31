//! What the user and AIs can do to the network game of the scene.

use crate::file::{SceneScript, WriteScript, new_game};
use bevy_reflect::Reflect;
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar, WorldView};
use engine_api::Assets;
use engine_api::ecs::Component;
use network_script_types::Script;
use network_types::{NetworkError, ScriptFile};
use serde_json::json;

/// Adds all of them.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    registrar.action(ActionLook::<CreateGame>::new("Create a protocol"));
    registrar.action(ActionLook::<ReadProtocol>::new("Read the protocol"));
    registrar.action(ActionLook::<WriteProtocol>::new("Change the protocol"));
}

/// Makes a game for several players of the scene: adds an object with a new script, that tells what
/// the games send to each other. The answer is the path of the script.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "network.create")]
pub struct CreateGame {}

impl Action for CreateGame {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        match SceneScript::is_in(ctx.world) {
            true => Err(ActionError::new(tr("The scene already has a protocol"))),
            false => Ok(()),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let game = new_game(ctx.world);
        let (path, change) = game.ok_or_else(|| ActionError::new(tr("There is no project")))?;
        ctx.answer = path.into();
        ctx.commands.run(tr("Create a protocol"), change);
        Ok(())
    }
}

/// Gives the text of the script of the scene, in Lua, as `text`. Changes nothing. The script in
/// `network/game.lua` of a new game shows what it can have.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "network.read_script")]
pub struct ReadProtocol {}

impl Action for ReadProtocol {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let path = path_of(ctx.world, None)?;
        let text = read(ctx.world, &path)?;
        ctx.answer = json!({ "path": path, "text": text });
        Ok(())
    }
}

/// Replaces the whole script of the scene. If it is not valid Lua, the answer tells why as `problem`,
/// with the line: it is written anyway, but no game can use it. The rest is only checked when games
/// start, such as the messages that it declares: `network.read_games` then gives their state, which
/// tells why they failed.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "network.write_script")]
pub struct WriteProtocol {
    /// The path of the script from the folder of the assets, or the one of the scene.
    pub script: Option<String>,
    /// The new text, in Lua.
    pub text: String,
    /// What the file must have, not to lose what another program wrote. Without it, the text
    /// replaces whatever is there.
    pub expected: Option<String>,
}

impl Action for WriteProtocol {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        let path = path_of(ctx.world, self.script.as_deref())?;
        let there = read(ctx.world, &path)?.unwrap_or_default();
        match self.expected.as_ref().is_none_or(|text| *text == there) {
            true => Ok(()),
            false => Err(ActionError::new(tr_with(
                "“{path}” was changed by another program",
                &[("path", &path)],
            ))),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let path = path_of(ctx.world, self.script.as_deref())?;
        let there = read(ctx.world, &path)?;
        if let Err(error) = Script::parse(&*self.text) {
            ctx.answer = json!({ "problem": error.to_string() });
        }
        let change = WriteScript::new(path, there, self.text);
        ctx.commands.run(tr("Change the protocol"), change);
        Ok(())
    }
}

/// The path of a script, from the folder of the assets.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `given` - The one of the settings, or none for the script of the scene.
fn path_of(world: WorldView, given: Option<&str>) -> Result<String, ActionError> {
    if let Some(path) = given {
        return Ok(path.to_owned());
    }
    let mut script = SceneScript::default();
    match script.refresh(world) {
        true => Ok(script.path),
        false => Err(ActionError::new(tr("The scene has no protocol"))),
    }
}

/// What is in a script, or `None` if there is no file.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `path` - From the folder of the assets.
fn read(world: WorldView, path: &str) -> Result<Option<String>, ActionError> {
    let wrong = |error: NetworkError| ActionError::new(error.to_string());
    let assets = world.resource::<Assets>();
    let assets = assets.ok_or_else(|| ActionError::new(tr("There is no project")))?;
    let file = ScriptFile::new(&assets.folder, path).map_err(wrong)?;
    match file.path().exists() {
        true => file.read().map(Some).map_err(wrong),
        false => Ok(None),
    }
}
