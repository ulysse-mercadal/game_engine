//! Runs several games next to the scene, as [`editor_api::Party`] asks.

use crate::Editor;
use crate::panels::Saver;
use editor_api::egui::Ui;
use editor_api::ui_kit::tr_with;
use editor_api::{GameState, Level, Party, PartyGame, PartyMember, PartyRequest, WorldView};
use engine::{Engine, PluginState};
use engine_api::apply_safely;
use engine_api::ecs::Scene;
use std::time::Duration;

/// The games that run.
#[derive(Default)]
pub(crate) struct RunningParty {
    games: Vec<RunningGame>,
    is_paused: bool,
    /// Time to add even if the games are paused.
    step: Duration,
}

struct RunningGame {
    member: PartyMember,
    engine: Engine,
    /// Plugins that were told to have stopped.
    stopped: Vec<&'static str>,
}

impl RunningParty {
    fn state(&self) -> GameState {
        match self.games.is_empty() {
            true => GameState::Stopped,
            false if self.is_paused => GameState::Paused,
            false => GameState::Running,
        }
    }

    /// For the panels.
    pub fn view(&self) -> Party<'_> {
        let games = self.games.iter().map(|game| PartyGame {
            name: &game.member.name,
            launch: &game.member.launch,
            world: WorldView::new(game.engine.world()),
        });
        Party::new(self.state(), games.collect())
    }

    /// Whether the games run, and are not paused.
    pub fn is_running(&self) -> bool {
        self.state() == GameState::Running
    }

    /// The engine of a game.
    ///
    /// # Arguments
    ///
    /// * `game` - The position of the game.
    pub fn engine(&self, game: usize) -> Option<&Engine> {
        self.games.get(game).map(|game| &game.engine)
    }

    /// The engine of each game.
    pub fn engines(&self) -> impl Iterator<Item = &Engine> {
        self.games.iter().map(|game| &game.engine)
    }

    /// Runs a frame of each game. Returns what went wrong.
    ///
    /// # Arguments
    ///
    /// * `time` - The time since the last frame.
    fn update(&mut self, time: Duration) -> Vec<String> {
        let mut problems = Vec::new();
        for game in &mut self.games {
            let failures = game.engine.update(time);
            let mut texts: Vec<_> = failures.iter().map(ToString::to_string).collect();
            texts.extend(game.newly_stopped());
            let name = &game.member.name;
            problems.extend(texts.iter().map(|text| format!("{name}: {text}")));
        }
        problems
    }
}

impl RunningGame {
    /// Starts a game, which then lives on its own.
    ///
    /// What fails in the first frames fails again in the next ones, so it is not told
    /// here.
    ///
    /// # Arguments
    ///
    /// * `member` - Who plays it.
    /// * `editor` - What has the plugins.
    /// * `scene` - Where it starts.
    /// * `savers` - What knows the files that are not saved yet.
    ///
    /// # Errors
    ///
    /// Fails if the plugins or the scene do not load again.
    fn start(
        member: PartyMember,
        editor: &Engine,
        scene: &Scene,
        savers: &[Saver],
    ) -> Result<Self, String> {
        let mut engine = editor.twin().map_err(|error| error.to_string())?;
        let world = engine.world_mut();
        world.load_scene(scene).map_err(|error| error.to_string())?;
        world.insert_resource(member.launch.clone());
        for saver in savers {
            let scene = WorldView::new(editor.world());
            saver.item.call(|item| item.lend(scene, world));
        }
        engine.settle();
        engine.restart();
        Ok(Self {
            member,
            engine,
            stopped: Vec::new(),
        })
    }

    /// Why plugins stopped since the last call.
    fn newly_stopped(&mut self) -> Vec<String> {
        let mut texts = Vec::new();
        for plugin in self.engine.plugins() {
            let id = plugin.manifest.id;
            if let PluginState::Failed(reason) = plugin.state
                && !self.stopped.contains(&id)
            {
                self.stopped.push(id);
                let names = [("id", &id as _), ("reason", &reason as _)];
                texts.push(tr_with("{id} stopped: {reason}", &names));
            }
        }
        texts
    }
}

impl Editor {
    /// Does what the panels asked for the games of the players.
    ///
    /// # Arguments
    ///
    /// * `requests` - What they asked for.
    pub(crate) fn run_party_requests(&mut self, requests: Vec<PartyRequest>) {
        for request in requests {
            match request {
                PartyRequest::Start(members) => self.start_party(members),
                PartyRequest::Stop => self.stop_party(),
                PartyRequest::Pause(is_paused) => {
                    self.party.is_paused = is_paused;
                    if !is_paused {
                        self.forget_players(true);
                    }
                }
                PartyRequest::Step => {
                    self.party.is_paused = true;
                    self.party.step = self.engine.schedule().fixed_step();
                }
                PartyRequest::Change(game, command) => {
                    let Some(game) = self.party.games.get_mut(game) else {
                        continue;
                    };
                    let done = apply_safely(command, game.engine.world_mut());
                    if let Err(error) = done {
                        self.report("game", error.to_string());
                    }
                }
            }
        }
    }

    /// Starts a game for each player, from the scene as it is, without the previews. If one of
    /// them cannot start, there is none.
    ///
    /// # Arguments
    ///
    /// * `members` - The players.
    fn start_party(&mut self, members: Vec<PartyMember>) {
        self.stop_party();
        self.release();
        let previews = self.hide_previews();
        let scene = self.engine.world_mut().save_scene();
        let scene = scene.map_err(|error| error.to_string());
        let savers = self.panels.savers();
        let games = scene.and_then(|scene| {
            let start = |member| RunningGame::start(member, &self.engine, &scene, &savers);
            let games = members.into_iter().map(start);
            games.collect::<Result<Vec<_>, _>>()
        });
        self.apply_quietly(previews);
        match games {
            Ok(games) => self.party.games = games,
            Err(error) => {
                let text = tr_with("The game cannot start: {error}", &[("error", &error)]);
                self.report("game", text);
            }
        }
    }

    pub(crate) fn stop_party(&mut self) {
        self.party = RunningParty::default();
        self.forget_players(true);
    }

    /// Lets the time go by in the games.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    pub(crate) fn update_party(&mut self, ui: &Ui) {
        let time = match self.party.state() {
            GameState::Stopped => return,
            GameState::Paused => std::mem::take(&mut self.party.step),
            GameState::Running => {
                ui.request_repaint();
                Duration::from_secs_f32(ui.input(|input| input.unstable_dt).max(0.0))
            }
        };
        for problem in self.party.update(time) {
            self.messages.add(Level::Error, "game", problem);
        }
    }
}
