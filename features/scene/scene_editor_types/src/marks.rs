use editor_api::WorldView;
use engine_api::ecs::Entity;
use glam::Vec3;
use scene_types::{GlobalTransform, Mesh};

engine_api::extension_point! {
    /// Objects that have no mesh, but that the user can see and click in the view.
    pub ViewMarks("scene.view_marks"): dyn ViewMark
}

/// Draws objects with lines, in front of the rest.
pub trait ViewMark: Send + Sync {
    /// What to show while these objects are selected.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `selected` - The objects.
    fn marks(&self, world: WorldView, selected: &[Entity]) -> Vec<Mark>;
}

/// Lines that select an object, in the world.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub entity: Entity,
    /// Red, green and blue, linear. The one of the text without it. What is selected has its own.
    pub color: Option<Vec3>,
    pub lines: Vec<[Vec3; 2]>,
}

impl Mark {
    /// Three lines that cross at the place of an object, along its axes.
    ///
    /// # Arguments
    ///
    /// * `entity` - The object.
    /// * `place` - Where it is.
    /// * `size` - The length of half of a line, for the object.
    pub fn cross(entity: Entity, place: &GlobalTransform, size: f32) -> Self {
        let ends = Vec3::AXES.map(|axis| [-axis, axis].map(|end| end * size));
        let lines = ends.map(|ends| ends.map(|end| place.affine.transform_point3(end)));
        Self {
            entity,
            color: None,
            lines: lines.to_vec(),
        }
    }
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
    /// * `world` - Where to look.
    /// * `entity` - The object.
    /// * `name` - The asset of the mesh, since an object can have several.
    /// * `mesh` - What this asset is.
    fn bounds(
        &self,
        world: WorldView,
        entity: Entity,
        name: &str,
        mesh: &Mesh,
    ) -> Option<[Vec3; 2]>;

    /// The whole mesh of an object, which takes longer. `None` if it keeps its shape.
    ///
    /// # Arguments
    ///
    /// * `world` - Where to look.
    /// * `entity` - The object.
    /// * `name` - The asset of the mesh, since an object can have several.
    /// * `mesh` - What this asset is.
    fn shape(&self, world: WorldView, entity: Entity, name: &str, mesh: &Mesh) -> Option<Mesh>;

    /// A number that changes with the [`shape`](Self::shape), to know when to ask for it again.
    /// `None` if the mesh keeps its shape.
    ///
    /// # Arguments
    ///
    /// * `world` - Where to look.
    /// * `entity` - The object.
    /// * `name` - The asset of the mesh, since an object can have several.
    /// * `mesh` - What this asset is.
    fn pose(&self, world: WorldView, entity: Entity, name: &str, mesh: &Mesh) -> Option<u64>;
}
