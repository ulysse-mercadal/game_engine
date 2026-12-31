//! What a plugin asks the panels of the scene to do.

use engine_api::ecs::{Entity, Resource};

/// The object whose name the user wants to write. The panel with the objects takes it, and forgets it if it is not
/// drawn at that time. It is in the session.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[resource(id = "scene.asked_name")]
pub struct AskedName(pub Option<Entity>);
