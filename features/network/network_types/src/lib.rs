//! Contract between the plugin that connects games and those that add to it: transports,
//! kinds of fields, functions for scripts, and defects of the simulated link.

mod bits;
mod components;
mod effect;
mod field;
mod function;
mod protocol;
mod script;
mod status;
mod transport;
mod wanted;

pub use bits::{BitReader, BitWriter};
pub use components::{NetworkGame, NetworkPlayer};
pub use effect::{Fate, LinkConditions, LinkEffect, LinkEffects, Random};
pub use field::{FieldKind, FieldKinds, FieldOption};
pub use function::{GameHost, Parameter, ParameterKind, ScriptFunction, ScriptFunctions, Side};
pub use protocol::{Field, Message, Protocol, Sender};
pub use script::{Moment, ScriptFile, Stamp};
pub use status::{
    Direction, LinkState, LoggedMessage, NetworkProblem, NetworkStatus, PeerStatus, Traffic,
};
pub use transport::{Endpoint, Peer, Transport, TransportEvent, Transports};
pub use wanted::WantedPlayer;

/// Why something of the network does not work, for the user to read.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct NetworkError(String);

impl NetworkError {
    /// An error with a message for who makes the game.
    ///
    /// # Arguments
    ///
    /// * `message` - What went wrong.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}
