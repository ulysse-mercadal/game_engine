use ecs::Resource;

/// How the program started the game, for the plugin that lets several people play.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
#[resource(id = "engine.launch")]
pub enum Launch {
    /// Nobody else plays.
    #[default]
    Alone,
    /// Waits for others at this address, such as `0.0.0.0:7777`.
    Host(String),
    /// Joins the game at this address.
    Join(String),
}
