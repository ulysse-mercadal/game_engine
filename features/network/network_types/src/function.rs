use crate::NetworkError;
use engine_api::ecs::{Entity, Value, World};
use std::time::Duration;

engine_api::extension_point! {
    /// What scripts can do. Each one is a function in Lua, and a block.
    pub ScriptFunctions("network.functions"): dyn ScriptFunction
}

/// Something that a script can do or ask.
pub trait ScriptFunction: Send + Sync {
    /// In Lua.
    fn name(&self) -> &'static str;

    fn parameters(&self) -> &'static [Parameter];

    /// Whether it gives a value, instead of doing something.
    fn gives_value(&self) -> bool;

    /// There are as many arguments as parameters. Those that the script left out are null.
    fn call(&self, host: &mut dyn GameHost, arguments: &[Value]) -> Result<Value, NetworkError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parameter {
    pub name: &'static str,
    pub kind: ParameterKind,
}

/// What a parameter is for, so that the editor can help to choose it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterKind {
    Any,
    Number,
    Text,
    /// The number of an object, see [`GameHost::entity`].
    Object,
    /// The name of an object.
    ObjectName,
    /// The id of a component.
    Component,
    /// The path of a field in the component that comes before.
    ComponentField,
    /// The name of a [`Key`](engine_api::Key).
    Key,
    /// The name of a message.
    Message,
    /// The fields of the message that comes before.
    MessageValues,
    /// The number of a player.
    Player,
    Side,
}

/// One end of the connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Server,
    Client,
}

impl Side {
    pub const ALL: [Self; 2] = [Self::Server, Self::Client];

    /// In scripts.
    pub fn name(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Client => "client",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|side| side.name() == name)
    }
}

/// The game as a function of a script sees it.
pub trait GameHost {
    fn world(&self) -> &World;

    fn world_mut(&mut self) -> &mut World;

    fn side(&self) -> Side;

    /// The entity with this number, which is the same in every game. `None` if it is gone.
    fn entity(&self, number: u64) -> Option<Entity>;

    /// See [`GameHost::entity`]. `None` if the entity did not come from the scene.
    fn number(&self, entity: Entity) -> Option<u64>;

    /// The number of this player, from 1. `None` for the server.
    fn player(&self) -> Option<u32>;

    /// Those who play now, for the server.
    fn players(&self) -> Vec<u32>;

    /// Since the game started.
    fn time(&self) -> Duration;

    /// Time to simulate: between two ticks, or two frames.
    fn delta(&self) -> Duration;

    /// How long a packet takes to go to the server and back.
    fn ping(&self) -> Option<Duration>;

    /// Sends a message to a player, or to all of them. A client can only send to the server,
    /// and gives `None`.
    fn send(
        &mut self,
        player: Option<u32>,
        message: &str,
        values: &Value,
    ) -> Result<(), NetworkError>;

    /// Shows a text to who makes the game.
    fn log(&mut self, text: String);
}
