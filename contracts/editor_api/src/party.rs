use crate::{GameState, WorldView};
use engine_api::{Command, Launch};

/// Several games that run at once inside the editor, each with its own copy of the scene, such
/// as a server and those who play on it. The scene does not change.
///
/// What a panel asks for is done after every panel is drawn, and what an action asks for after it.
#[derive(Default)]
pub struct Party<'a> {
    state: GameState,
    games: Vec<PartyGame<'a>>,
    requests: Vec<PartyRequest>,
}

/// One of the games.
pub struct PartyGame<'a> {
    pub name: &'a str,
    pub launch: &'a Launch,
    pub world: WorldView<'a>,
}

/// A game to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartyMember {
    /// What the user reads, already translated.
    pub name: String,
    pub launch: Launch,
}

/// What a panel asks for, for the editor.
pub enum PartyRequest {
    Start(Vec<PartyMember>),
    Stop,
    Pause(bool),
    Step,
    Change(usize, Box<dyn Command>),
}

impl<'a> Party<'a> {
    /// Whether the games are stopped, running or paused.
    pub fn state(&self) -> GameState {
        self.state
    }

    /// Those that run, in the order in which they were given to [`start`](Self::start). They
    /// are the numbers that a [`ViewRequest`](crate::ViewRequest) can have.
    pub fn games(&self) -> &[PartyGame<'a>] {
        &self.games
    }

    /// Starts a game for each member, in this order, from the scene as it is now. Those that
    /// run are stopped.
    ///
    /// # Arguments
    ///
    /// * `members` - Who plays in each game, and how.
    pub fn start(&mut self, members: Vec<PartyMember>) {
        self.requests.push(PartyRequest::Start(members));
    }

    /// Stops every game.
    pub fn stop(&mut self) {
        self.requests.push(PartyRequest::Stop);
    }

    /// Pauses every game, or lets them go on.
    ///
    /// # Arguments
    ///
    /// * `is_paused` - Whether they are paused.
    pub fn pause(&mut self, is_paused: bool) {
        self.requests.push(PartyRequest::Pause(is_paused));
    }

    /// Runs a single frame of each game, which are then paused.
    pub fn step(&mut self) {
        self.requests.push(PartyRequest::Step);
    }

    /// Changes something in one of the games, until it stops. It is not undone.
    ///
    /// # Arguments
    ///
    /// * `game` - The position of the game.
    /// * `command` - The change.
    pub fn change(&mut self, game: usize, command: impl Command + 'static) {
        let command = Box::new(command);
        self.requests.push(PartyRequest::Change(game, command));
    }
}

/// For the editor.
impl<'a> Party<'a> {
    /// What the panels see of the games. For the editor.
    ///
    /// # Arguments
    ///
    /// * `state` - Whether they run.
    /// * `games` - The games.
    pub fn new(state: GameState, games: Vec<PartyGame<'a>>) -> Self {
        Self {
            state,
            games,
            requests: Vec::new(),
        }
    }

    /// What the panels asked for, once. For the editor.
    pub fn take_requests(&mut self) -> Vec<PartyRequest> {
        std::mem::take(&mut self.requests)
    }
}
