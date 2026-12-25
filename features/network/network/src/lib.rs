//! Lets several people play together, with the protocol that a script describes.
//!
//! The server and each client run their own game. This plugin only knows how to give messages
//! from one to another: transports, kinds of fields, functions of scripts and defects of the
//! link are extensions.

mod codec;
mod connection;
mod host;
mod link;
mod packet;
mod script;
mod session;
mod values;
mod watch;

use engine_api::ecs::{
    Access, Entity, FnSystem, Phase, Resource, SceneNumber, SystemConfig, World,
};
use engine_api::{
    Assets, Extensions, Launch, LogicPlugin, LogicRegistrar, Manifest, export_plugin,
};
use network_types::{
    FieldKinds, LinkConditions, LinkEffects, LinkState, NetworkError, NetworkGame, NetworkPlayer,
    NetworkStatus, ScriptFile, ScriptFunctions, Transports, WantedPlayer,
};
use session::{Opening, Session};
use std::time::Duration;
use watch::Watch;

#[derive(Default)]
struct NetworkPlugin;

export_plugin!(NetworkPlugin);

impl LogicPlugin for NetworkPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("network", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<NetworkGame>();
        registrar.component::<NetworkPlayer>();
        registrar.component::<SceneNumber>();
        registrar.extension_point::<Transports>();
        registrar.extension_point::<FieldKinds>();
        registrar.extension_point::<ScriptFunctions>();
        registrar.extension_point::<LinkEffects>();
        registrar.shared_resource::<Extensions>();
        registrar.shared_resource::<Assets>();
        registrar.shared_resource::<Launch>();
        registrar.resource(Running::default());
        registrar.resource(LinkConditions::default());
        registrar.resource(WantedPlayer::default());
        registrar.game_resource(NetworkStatus::default());
        // The script can touch anything, so it needs the whole world.
        let system = FnSystem::new("network.session", Access::new(), |ctx| {
            let delta = ctx.time().delta;
            ctx.deferred().run(move |world| step(world, delta));
        });
        registrar.system(Phase::Input, SystemConfig::new(system).only_in_game());
    }
}

#[derive(Resource, Default)]
#[resource(id = "network.running")]
struct Running(Option<Session>);

fn step(world: &mut World, delta: Duration) {
    let launch = world.resource::<Launch>().map(|launch| launch.clone());
    let launch = launch.unwrap_or_default();
    let status = world.resource::<NetworkStatus>().map(|it| it.state.clone());
    let is_over = matches!(status, None | Some(LinkState::Failed(_)));
    if launch == Launch::Alone || is_over {
        // What was open closes.
        world.insert_resource(Running::default());
        return;
    }
    let running = world.insert_resource(Running::default());
    // The status is new each time a game starts.
    let known = running.and_then(|running| running.0);
    let known = known.filter(|_| status != Some(LinkState::Off));
    let wanted = world.resource::<WantedPlayer>().map_or(0, |it| it.0);
    let session = known.map_or_else(|| start(world, Opening::new(launch, wanted)), Ok);
    let result = session.and_then(|session| run(world, session, delta));
    match result {
        Ok(session) => _ = world.insert_resource(Running(Some(session))),
        Err(error) => {
            if let Some(mut status) = world.resource_mut::<NetworkStatus>() {
                status.state = LinkState::Failed(error.to_string());
            }
        }
    }
}

/// Runs a frame, with the latest version of the script.
fn run(world: &mut World, mut session: Session, delta: Duration) -> Result<Session, NetworkError> {
    if let Some(text) = session.changed_script()
        && let Some(extensions) = world.resource::<Extensions>()
    {
        session.reload(text, &extensions);
    }
    session.step(world, delta)?;
    match session.next_opening() {
        Some(opening) => {
            // Its address is free again.
            drop(session);
            start(world, opening)
        }
        None => Ok(session),
    }
}

fn start(world: &World, opening: Opening) -> Result<Session, NetworkError> {
    let games = world.query::<(Entity, &NetworkGame)>();
    let game = games.iter().find(|(_, game)| !game.script.is_empty());
    let path = game.map(|(_, game)| game.script.clone());
    let path = path.ok_or_else(|| {
        NetworkError::new("no object of the scene has a `NetworkGame` with a script")
    })?;
    let missing = || NetworkError::new("the engine has no assets");
    let folder = world
        .resource::<Assets>()
        .ok_or_else(missing)?
        .folder
        .clone();
    let file = ScriptFile::new(&folder, &path)?;
    let (watch, text) = Watch::new(path, file)?;
    let extensions = world.resource::<Extensions>().ok_or_else(missing)?;
    Session::start(opening, watch, &text, &extensions)
}
