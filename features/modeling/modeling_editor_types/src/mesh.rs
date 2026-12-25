//! The mesh that an action changes.

use edit_mesh_types::{EditMesh, EditableMesh, StoredMesh};
use editor_api::ui_kit::tr;
use editor_api::{ActionContext, ActionError};
use engine_api::Assets;
use engine_api::ecs::Entity;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// The mesh of an object, that an action changes.
pub struct MeshToChange {
    pub object: Entity,
    pub path: String,
    pub mesh: Arc<EditMesh>,
}

impl MeshToChange {
    /// Finds the one of an object.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `object` - The one of its settings, or none for the last selected object.
    ///
    /// # Errors
    ///
    /// Fails if there is no mesh to change, or while a game runs.
    pub fn of(ctx: &ActionContext, object: Option<Entity>) -> Result<Self, ActionError> {
        ctx.check_stopped()?;
        Self::read(ctx, object)
    }

    /// The same, for an action that changes nothing.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `object` - The one of its settings, or none for the last selected object.
    ///
    /// # Errors
    ///
    /// Fails if the object has no mesh that can be edited.
    pub fn read(ctx: &ActionContext, object: Option<Entity>) -> Result<Self, ActionError> {
        let object = ctx.object(object)?;
        let path = ctx.world.get::<EditableMesh>(object);
        let no_mesh = || {
            ActionError::new(tr(
                "The object has no mesh of its own. `mesh.make_editable` gives it one.",
            ))
        };
        let path = path.ok_or_else(no_mesh)?.path.clone();
        let assets = ctx.world.resource::<Assets>();
        let mesh = assets.and_then(|assets| Some(assets.get::<StoredMesh>(&path)?.0.clone()));
        let mesh = mesh.ok_or_else(|| ActionError::new(tr("The mesh is not read yet")))?;
        Ok(Self { object, path, mesh })
    }

    /// Something that changes when vertices, edges or faces are added, removed or get other numbers.
    /// Moving them keeps it.
    pub fn version(&self) -> String {
        let mut hasher = DefaultHasher::new();
        self.mesh.positions().len().hash(&mut hasher);
        self.mesh.edges().hash(&mut hasher);
        for face in self.mesh.faces() {
            face.len().hash(&mut hasher);
            let corners = face.indices();
            corners.for_each(|corner| self.mesh.corner_vertex(corner).hash(&mut hasher));
        }
        format!("{:016x}", hasher.finish())
    }

    /// Refuses numbers of elements that were read before the mesh changed.
    ///
    /// # Arguments
    ///
    /// * `expected` - The version that they are from, if it is known.
    ///
    /// # Errors
    ///
    /// Fails if it is not the one of the mesh.
    pub fn check_version(&self, expected: Option<&str>) -> Result<(), ActionError> {
        match expected.is_none_or(|expected| expected == self.version()) {
            true => Ok(()),
            false => Err(ActionError::new(tr(
                "The mesh changed since its elements were read: read them again",
            ))),
        }
    }
}
