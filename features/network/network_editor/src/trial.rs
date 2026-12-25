//! Tries the scene with several players, with a network as bad as wanted between them.

use crate::file::SceneScript;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{
    Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook, GameState,
    PartyGame, PartyMember, WorldView,
};
use engine_api::ecs::{Component, Resource, SceneNumber, Value, World};
use engine_api::{Command, CommandError, Extensions, Launch};
use network_editor_types::{EffectLooks, LinkPresets};
use network_types::{
    Direction, LinkConditions, LinkEffects, LinkState, NetworkStatus, WantedPlayer,
};
use scene_types::{Name, Transform};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::net::{Ipv4Addr, TcpListener, UdpSocket};

pub const MOST_PLAYERS: usize = 4;
/// Another program can take a port between two looks.
const PORT_TRIES: usize = 20;
/// How many messages are read when nothing else is asked.
const USUAL_MESSAGES: usize = 20;

/// Adds the actions.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let most = MOST_PLAYERS as f64;
    let players = FieldLook::new("players", "Players").limits(1.0, most);
    registrar.action(ActionLook::<StartGames>::new("Start the games").field(players));
    registrar.action(ActionLook::<ControlGames>::new("Control the games"));
    let player = FieldLook::new("player", "Player").limits(1.0, most);
    registrar.action(ActionLook::<SetLink>::new("Simulate a network").field(player));
    registrar.action(ActionLook::<ReadGames>::new("Read the games"));
    registrar.action(ActionLook::<ReadMessages>::new("Read the messages"));
}

/// How to start the games. It is in the session.
#[derive(Resource, Clone)]
#[resource(id = "network_editor.trial")]
pub struct Trial {
    pub players: usize,
    /// Of the link of each player.
    pub conditions: Vec<LinkConditions>,
}

impl Default for Trial {
    fn default() -> Self {
        Self {
            players: 2,
            conditions: vec![LinkConditions::default(); MOST_PLAYERS],
        }
    }
}

/// Starts the scene for several players at once, each with its own game: a server, then the players
/// that join it. The scene must have a protocol, and does not change. Those that run already start
/// again. They take a moment to connect: wait, then read them with `network.read_games`.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "network.start_games")]
pub struct StartGames {
    /// How many play, or as many as last time.
    pub players: Option<u32>,
}

impl Action for StartGames {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        problem(ctx.world, ctx.game).map_or(Ok(()), |problem| Err(ActionError::new(problem)))
    }

    /// Each player is told its number, since the first one to join is not always the first one of the
    /// list.
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let port = free_port();
        let port = port.ok_or_else(|| ActionError::new(tr("No port of this computer is free")))?;
        let address = format!("{}:{port}", Ipv4Addr::LOCALHOST);
        let trial = ctx.session.get_or_default::<Trial>();
        trial.players = self
            .players
            .map_or(trial.players, |players| players as usize);
        let trial = trial.clone();
        let server = PartyMember {
            name: tr("Server").to_owned(),
            launch: Launch::Host(address.clone()),
        };
        let players = (0..trial.players).map(|player| PartyMember {
            name: player_name(player),
            launch: Launch::Join(address.clone()),
        });
        ctx.party
            .start(std::iter::once(server).chain(players).collect());
        let links = trial.conditions.into_iter().take(trial.players);
        for (index, conditions) in links.enumerate() {
            let game = index + 1;
            ctx.party.change(game, SetResource(conditions));
            let wanted = WantedPlayer(game as u32);
            ctx.party.change(game, SetResource(wanted));
        }
        Ok(())
    }
}

/// Stops, pauses or resumes the games of `network.start_games`, or runs a single frame of each.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "network.control_games")]
pub struct ControlGames {
    /// What to do with all of them.
    pub order: Order,
}

/// What games can be told.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Order {
    #[default]
    Stop,
    Pause,
    Resume,
    NextFrame,
}

impl Action for ControlGames {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        match ctx.party.state() {
            GameState::Stopped => Err(ActionError::new(tr("Start the games first"))),
            _ => Ok(()),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        match self.order {
            Order::Stop => ctx.party.stop(),
            Order::Pause => ctx.party.pause(true),
            Order::Resume => ctx.party.pause(false),
            Order::NextFrame => ctx.party.step(),
        }
        Ok(())
    }
}

/// Makes the link of a player as bad as a real one, in the games that run and in the next ones: late,
/// irregular, with losses. `network.read_games` tells which defects and which usual networks there
/// are.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "network.set_link")]
pub struct SetLink {
    /// The number of the player, from 1, or none for all of them.
    pub player: Option<u32>,
    /// A usual network to start from, such as `Wi-Fi`, or none to keep the defects that are there.
    pub network: Option<String>,
    /// What to change then.
    pub defects: Vec<Defect>,
}

/// How strong a defect is.
#[derive(Reflect, Clone, Debug, Default)]
#[reflect(Default)]
pub struct Defect {
    /// Its id, such as `delay`.
    pub id: String,
    /// From 0, which removes it, to its largest amount, in its unit.
    pub amount: f32,
}

impl Action for SetLink {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let network = match &self.network {
            Some(label) => {
                let mut presets = presets(ctx.extensions).into_iter();
                let found = presets.find(|(known, _)| known == label);
                let text = || tr_with("There is no network `{name}`", &[("name", label)]);
                Some(found.ok_or_else(|| ActionError::new(text()))?.1)
            }
            None => None,
        };
        let known = effects(ctx.world, ctx.extensions);
        for defect in &self.defects {
            let found = known.iter().find(|effect| effect.id == defect.id);
            let text = || tr_with("There is no defect `{id}`", &[("id", &defect.id)]);
            let found = found.ok_or_else(|| ActionError::new(text()))?;
            if !(0.0..=found.largest).contains(&defect.amount) {
                let values = [("id", &defect.id as _), ("largest", &found.largest as _)];
                let text = tr_with("`{id}` must be between 0 and {largest}", &values);
                return Err(ActionError::new(text));
            }
        }
        let trial = ctx.session.get_or_default::<Trial>();
        let players = match self.player {
            Some(player) => player as usize - 1..player as usize,
            None => 0..MOST_PLAYERS,
        };
        let games = ctx.party.games().len();
        for player in players {
            let conditions = &mut trial.conditions[player];
            if let Some(amounts) = &network {
                conditions.amounts.clone_from(amounts);
            }
            let defects = self.defects.iter();
            let defects = defects.map(|defect| (defect.id.clone(), defect.amount));
            conditions.amounts.extend(defects);
            conditions.amounts.retain(|_, amount| *amount > 0.0);
            if player + 1 < games {
                let conditions = conditions.clone();
                ctx.party.change(player + 1, SetResource(conditions));
            }
        }
        Ok(())
    }
}

/// Tells how the games of `network.start_games` are doing: whether each one is connected, its ping,
/// what goes through, what went wrong, and `gap`, the object that is the farthest from where the
/// server says. Also gives the defects of each link, and those that `network.set_link` can change.
/// Changes nothing.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "network.read_games")]
pub struct ReadGames {}

impl Action for ReadGames {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let server = ctx.party.games().first();
        let games = ctx.party.games().iter();
        let games: Vec<_> = games.map(|game| describe(game, server)).collect();
        let effects = effects(ctx.world, ctx.extensions);
        let effects = effects.iter().map(|effect| {
            json!({
                "id": effect.id,
                "largest": effect.largest,
                "unit": effect.unit,
                "name": effect.label,
            })
        });
        let presets: BTreeMap<_, _> = presets(ctx.extensions).into_iter().collect();
        let trial = ctx.session.get_or_default::<Trial>();
        let links = trial.conditions.iter().take(trial.players);
        ctx.answer = json!({
            "state": format!("{:?}", ctx.party.state()),
            "games": games,
            "players": trial.players,
            "links": links.map(|link| &link.amounts).collect::<Vec<_>>(),
            "defects": effects.collect::<Vec<_>>(),
            "networks": presets,
        });
        Ok(())
    }
}

/// Reads the last messages that a game of `network.start_games` sent and received, with their values.
/// Changes nothing.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "network.read_messages")]
pub struct ReadMessages {
    /// The number of a player, from 1, or 0 for the server.
    pub game: u32,
    /// Only those with this name.
    pub name: Option<String>,
    /// How many, or 20.
    pub count: Option<u32>,
}

impl Action for ReadMessages {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let game = ctx.party.games().get(self.game as usize);
        let game = game.ok_or_else(|| ActionError::new(tr("This game does not run")))?;
        let status = game.world.resource::<NetworkStatus>();
        let status = status.ok_or_else(|| ActionError::new(tr("This game does not run")))?;
        let name = self.name.as_ref();
        let wanted = status.messages.iter().rev();
        let wanted = wanted.filter(|it| name.is_none_or(|name| it.name == *name));
        let count = self.count.map_or(USUAL_MESSAGES, |count| count as usize);
        let messages = wanted.take(count).map(|message| {
            json!({
                "seconds": message.time.as_secs_f32(),
                "sent": message.direction == Direction::Sent,
                "player": message.player,
                "name": message.name,
                "values": message.values,
                "bytes": message.bytes.len(),
            })
        });
        let mut messages: Vec<_> = messages.collect();
        messages.reverse();
        ctx.answer = json!(messages);
        Ok(())
    }
}

/// Why the games cannot start, for the user.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `game` - What the game of the scene does.
pub fn problem(world: WorldView, game: GameState) -> Option<&'static str> {
    if !SceneScript::is_in(world) {
        Some(tr("The scene has no protocol yet"))
    } else if game != GameState::Stopped {
        Some(tr("Stop the game of the scene first"))
    } else {
        None
    }
}

/// How a game is doing, for an AI.
///
/// # Arguments
///
/// * `game` - The game.
/// * `server` - The one that it should look like.
fn describe(game: &PartyGame, server: Option<&PartyGame>) -> Value {
    let Some(status) = game.world.resource::<NetworkStatus>() else {
        return json!({ "name": game.name });
    };
    let peers = status.peers.values().map(|peer| {
        json!({
            "player": peer.player,
            "ping_ms": peer.ping.map(|ping| ping.as_millis()),
            "lost": peer.loss,
            "sent_bytes_per_second": peer.sent.rate,
            "received_bytes_per_second": peer.received.rate,
        })
    });
    let is_player = status.state == LinkState::Connected;
    let server = server.filter(|_| is_player);
    let gap = server.and_then(|server| widest_gap(game.world, server.world));
    let problems = status.problems.iter().rev().take(4);
    json!({
        "name": game.name,
        "state": format!("{:?}", status.state),
        "peers": peers.collect::<Vec<_>>(),
        "problems": problems.map(|problem| &problem.text).collect::<Vec<_>>(),
        "gap": gap.map(|(meters, object)| json!({ "meters": meters, "object": object })),
    })
}

/// How far an object is from where the server says, for the farthest one, with its name.
///
/// # Arguments
///
/// * `game` - The game of a player.
/// * `server` - The one that it should look like.
pub fn widest_gap(game: WorldView, server: WorldView) -> Option<(f32, String)> {
    let objects = server.query::<(&SceneNumber, &Transform)>();
    let there: HashMap<_, _> = objects
        .iter()
        .map(|(number, transform)| (number.0, transform.translation))
        .collect();
    let objects = game.query::<(&SceneNumber, &Transform, &Name)>();
    let objects = objects.iter();
    let gaps = objects.filter_map(|(number, transform, name)| {
        let gap = there.get(&number.0)?.distance(transform.translation);
        Some((gap, name.0.clone()))
    });
    gaps.max_by(|a, b| a.0.total_cmp(&b.0))
}

/// What the user reads for a player.
///
/// # Arguments
///
/// * `player` - Its number, from 0.
pub fn player_name(player: usize) -> String {
    tr_with("Player {number}", &[("number", &(player + 1))])
}

/// The usual networks, with how strong each defect is.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
pub fn presets(extensions: &Extensions) -> Vec<(String, BTreeMap<String, f32>)> {
    let presets = extensions.get::<LinkPresets>().filter_map(|it| {
        it.call(|it| {
            let amounts = it.amounts.iter().map(|(id, it)| ((*id).to_owned(), *it));
            (it.label.to_owned(), amounts.collect())
        })
    });
    presets.collect()
}

/// A defect of the link that the user can set.
pub struct Effect {
    pub id: &'static str,
    order: i32,
    pub largest: f32,
    pub label: String,
    pub help: &'static str,
    pub unit: &'static str,
}

/// Every defect that a link can have, in order.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `extensions` - What the plugins bring to the editor.
pub fn effects(world: WorldView, extensions: &Extensions) -> Vec<Effect> {
    let Some(engine) = world.resource::<Extensions>() else {
        return Vec::new();
    };
    let effects = engine.get::<LinkEffects>().filter_map(|effect| {
        let (id, order, largest) = effect.call(|it| (it.id(), it.order(), it.largest()))?;
        let mut looks = extensions.get::<EffectLooks>();
        let look = looks.find_map(|it| it.call(|it| (it.id == id).then(|| it.clone())).flatten());
        Some(Effect {
            id,
            order,
            largest,
            label: look.as_ref().map_or(id, |it| tr(it.label)).to_owned(),
            help: look.as_ref().map_or("", |it| it.help),
            unit: look.as_ref().map_or("", |it| it.unit),
        })
    });
    let mut effects: Vec<_> = effects.collect();
    effects.sort_by_key(|effect| (effect.order, effect.id));
    effects
}

/// A port that no program uses, whatever the transport.
fn free_port() -> Option<u16> {
    let try_one = || {
        let first = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
        let port = first.local_addr().ok()?.port();
        UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).ok()?;
        Some(port)
    };
    (0..PORT_TRIES).find_map(|_| try_one())
}

struct SetResource<R>(R);

impl<R: Resource + Default> Command for SetResource<R> {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let before = world.insert_resource(self.0);
        Ok(Box::new(Self(before.unwrap_or_default())))
    }
}
