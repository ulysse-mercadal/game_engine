use engine_api::ecs::Resource;

/// The player that a game asks to be when it joins, or 0 for any. The server gives this number
/// if nobody has it. Without it, whoever joins first is the first player.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[resource(id = "network.wanted_player")]
pub struct WantedPlayer(pub u32);
