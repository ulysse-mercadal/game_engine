use bevy_reflect::Reflect;
use engine_api::ecs::Component;

/// Lets a scene be played by several people. Without it, each one plays alone.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "network.game", always_active)]
pub struct NetworkGame {
    /// The Lua file with the messages and what they do, from the folder of the assets.
    pub script: String,
}

/// The object of a player.
#[derive(Component, Reflect, Clone, Copy, Debug, PartialEq, Eq)]
#[component(id = "network.player", always_active)]
pub struct NetworkPlayer {
    /// They are counted from 1, in the order in which they join, except for those who ask for
    /// a number with [`WantedPlayer`](crate::WantedPlayer).
    pub number: u32,
}

impl Default for NetworkPlayer {
    fn default() -> Self {
        Self { number: 1 }
    }
}
