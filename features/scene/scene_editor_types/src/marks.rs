use editor_api::WorldView;
use engine_api::ecs::Entity;
use glam::Vec3;
use scene_types::Mesh;

engine_api::extension_point! {
    /// Objects that have no mesh, but that the user can see and click in the view.
    pub ViewMarks("scene.view_marks"): dyn ViewMark
}

/// Draws objects with lines, in front of the rest.
pub trait ViewMark: Send + Sync {
    /// What to show while these objects are selected.
    fn marks(&self, world: WorldView, selected: &[Entity]) -> Vec<Mark>;
}

/// Lines that select an object, in the world.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub entity: Entity,
    pub lines: Vec<[Vec3; 2]>,
}

engine_api::extension_point! {
    /// What changes the shape of meshes, for the mouse. It must agree with what is drawn, see
    /// `scene_render_types::MeshDeformers`.
    pub MeshShapes("scene.mesh_shapes"): dyn MeshShape
}

pub trait MeshShape: Send + Sync {
    /// The corners around a mesh of an object. `None` if it keeps its shape.
    ///
    /// # Arguments
    ///
    /// * `world` - where to look
    /// * `entity` - the object
    /// * `name` - the asset of the mesh, since an object can have several
    /// * `mesh` - what this asset is
    fn bounds(
        &self,
        world: WorldView,
        entity: Entity,
        name: &str,
        mesh: &Mesh,
    ) -> Option<[Vec3; 2]>;

    /// The whole mesh, which takes longer. The arguments are the same.
    fn shape(&self, world: WorldView, entity: Entity, name: &str, mesh: &Mesh) -> Option<Mesh>;
}
