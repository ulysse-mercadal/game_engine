use crate::{Peer, Protocol, Side};
use engine_api::ecs::{Resource, Value};
use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

/// What the network does, for panels and for the rest of the game.
#[derive(Resource, Clone, Debug, Default)]
#[resource(id = "network.status")]
pub struct NetworkStatus {
    pub state: LinkState,
    /// Where the server listens.
    pub address: String,
    /// `None` until a client is connected, and for the server.
    pub player: Option<u32>,
    pub protocol: Option<Protocol>,
    pub peers: BTreeMap<Peer, PeerStatus>,
    /// The latest messages, oldest first.
    pub messages: VecDeque<LoggedMessage>,
    /// How many messages there were before.
    pub forgotten: u64,
    /// What the script told, and what went wrong, oldest first.
    pub problems: VecDeque<NetworkProblem>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LinkState {
    /// This game is played alone.
    #[default]
    Off,
    Connecting,
    Connected,
    /// The server waits for players, or plays with them.
    Listening,
    /// It is over until the game starts again.
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PeerStatus {
    /// `None` for the server.
    pub player: Option<u32>,
    /// To go and come back.
    pub ping: Option<Duration>,
    /// Share of the latest packets sent that did not arrive, from 0 to 1. `None` if the
    /// transport hides it.
    pub loss: Option<f32>,
    pub sent: Traffic,
    pub received: Traffic,
}

/// What goes through in one direction.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Traffic {
    pub packets: u64,
    /// Without what the transport adds.
    pub bytes: u64,
    /// Bytes per second, during the last second.
    pub rate: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Sent,
    Received,
}

/// A message that was sent or received.
#[derive(Clone, Debug, PartialEq)]
pub struct LoggedMessage {
    /// Since the game started.
    pub time: Duration,
    pub direction: Direction,
    pub side: Side,
    /// At the other end. `None` for the server.
    pub player: Option<u32>,
    pub name: String,
    pub values: Value,
    /// What the fields take, without what tells which message it is.
    pub bytes: Vec<u8>,
}

/// A text for who makes the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkProblem {
    pub time: Duration,
    /// `false` for what the script tells on purpose.
    pub is_error: bool,
    pub text: String,
}

impl NetworkStatus {
    /// Older ones are forgotten.
    const MOST_MESSAGES: usize = 500;
    const MOST_PROBLEMS: usize = 100;

    /// Remembers a message, and forgets the oldest one if there are too many.
    ///
    /// # Arguments
    ///
    /// * `message` - The message.
    pub fn log_message(&mut self, message: LoggedMessage) {
        if self.messages.len() == Self::MOST_MESSAGES {
            self.messages.pop_front();
            self.forgotten += 1;
        }
        self.messages.push_back(message);
    }

    /// Remembers a problem, and forgets the oldest one if there are too many. The same
    /// error again takes the place of the one before, as the latest.
    ///
    /// # Arguments
    ///
    /// * `problem` - The problem.
    pub fn log_problem(&mut self, problem: NetworkProblem) {
        let is_same = |it: &NetworkProblem| {
            problem.is_error && it.is_error == problem.is_error && it.text == problem.text
        };
        self.problems.retain(|it| !is_same(it));
        if self.problems.len() == Self::MOST_PROBLEMS {
            self.problems.pop_front();
        }
        self.problems.push_back(problem);
    }
}
