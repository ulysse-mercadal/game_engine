//! What a script sees of the game while it runs.

use crate::codec::Codec;
use crate::connection::Connection;
use engine_api::ecs::{Entity, SceneNumber, Value, World};
use network_types::{GameHost, NetworkError, Side};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// For each time that the engine calls the script. Nothing would be left of the frame after
/// more than that.
const MOST_MESSAGES: usize = 10_000;
/// The list only shows the latest ones.
const MOST_LOGS: usize = 200;
const LONGEST_LOG: usize = 1000;

/// Everything that the functions of a script can use. It holds the world itself, for the
/// time of a step.
pub struct Host {
    pub world: World,
    pub side: Side,
    pub player: Option<u32>,
    pub players: Vec<u32>,
    pub time: Duration,
    pub delta: Duration,
    pub ping: Option<Duration>,
    pub codec: Arc<Codec>,
    pub largest_packet: usize,
    /// Messages to send.
    pub outbox: Vec<Outgoing>,
    pub logs: Vec<String>,
    /// Entities by number. They change rarely.
    pub entities: HashMap<u64, Entity>,
}

pub struct Outgoing {
    /// `None` for everyone at the other end.
    pub player: Option<u32>,
    pub message: usize,
    pub values: Value,
    pub body: Vec<u8>,
}

impl Host {
    /// Every entity of the scene, by its number.
    ///
    /// # Arguments
    ///
    /// * `world` - The world.
    pub fn find_entities(world: &World) -> HashMap<u64, Entity> {
        let numbers = world.query::<(Entity, &SceneNumber)>();
        let numbers = numbers.iter();
        numbers
            .map(|(entity, number)| (u64::from(number.0), entity))
            .collect()
    }
}

impl GameHost for Host {
    fn world(&self) -> &World {
        &self.world
    }

    fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    fn side(&self) -> Side {
        self.side
    }

    fn entity(&self, number: u64) -> Option<Entity> {
        let entity = self.entities.get(&number).copied();
        entity.filter(|entity| self.world.is_alive(*entity))
    }

    fn number(&self, entity: Entity) -> Option<u64> {
        let number = self.world.get::<SceneNumber>(entity)?;
        Some(u64::from(number.0))
    }

    fn player(&self) -> Option<u32> {
        self.player
    }

    fn players(&self) -> Vec<u32> {
        self.players.clone()
    }

    fn time(&self) -> Duration {
        self.time
    }

    fn delta(&self) -> Duration {
        self.delta
    }

    fn ping(&self) -> Option<Duration> {
        self.ping
    }

    fn send(
        &mut self,
        player: Option<u32>,
        message: &str,
        values: &Value,
    ) -> Result<(), NetworkError> {
        if player.is_some() && self.side == Side::Client {
            let text = "only the server chooses who gets a message";
            return Err(NetworkError::new(text));
        }
        let known = self.codec.protocol.message(message);
        let unknown = || NetworkError::new(format!("there is no message `{message}`"));
        let (index, declared) = known.ok_or_else(unknown)?;
        if !declared.sender.allows(self.side) {
            let side = self.side.name();
            let text = format!("the {side} may not send `{message}`");
            return Err(NetworkError::new(text));
        }
        let body = self.codec.encode(index, values)?;
        let largest = Connection::largest_message(self.largest_packet);
        if body.len() > largest {
            let size = body.len();
            let text = format!("`{message}` takes {size} bytes, and {largest} at most can go");
            return Err(NetworkError::new(text));
        }
        if self.outbox.len() >= MOST_MESSAGES {
            let text = format!("only {MOST_MESSAGES} messages can go at once");
            return Err(NetworkError::new(text));
        }
        self.outbox.push(Outgoing {
            player,
            message: index,
            values: values.clone(),
            body,
        });
        Ok(())
    }

    fn log(&mut self, text: String) {
        if self.logs.len() < MOST_LOGS {
            self.logs.push(text.chars().take(LONGEST_LOG).collect());
        }
    }
}
