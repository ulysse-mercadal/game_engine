use engine_api::ecs::Resource;
use glam::Vec3;

/// A point of the world that the user places, for operations to work from it: to turn around it, to
/// put things there. It is in the session.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
#[resource(id = "modeling.cursor")]
pub struct Cursor(pub Vec3);

/// The direction that the user copied from a mesh, in the world. It has no length before they do. It
/// is in the session.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
#[resource(id = "modeling.copied_normal")]
pub struct CopiedNormal(pub Vec3);
