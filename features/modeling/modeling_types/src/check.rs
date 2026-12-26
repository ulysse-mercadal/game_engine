use crate::OperationError;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::LogicRegistrar;
use engine_api::ecs::{Component, ComponentDescriptor, Value, component_from};
use std::marker::PhantomData;

engine_api::extension_point! {
    /// What the user can look for in a mesh, such as faces that cross. Add one with [`provide_check`].
    pub MeshChecks("modeling.mesh_checks"): dyn MeshCheckKind
}

/// Something to look for in a mesh, which does not change. The user sees it as colors.
///
/// Its fields are the settings. They are described like those of a component, but it is never put on an
/// entity.
pub trait MeshCheck: Component + Clone + Default {
    /// Looks at a mesh. It is called in the background, since it can take long.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh, turned and as large as it is in the world.
    ///
    /// # Errors
    ///
    /// Fails if the mesh does not have what the settings name.
    fn find(&self, mesh: &EditMesh) -> Result<Findings, OperationError>;
}

/// What a [`MeshCheck`] found.
#[derive(Clone, Debug, PartialEq)]
pub struct Findings {
    /// The kind of the elements. All the vertices have a color, but only the faces and the edges where
    /// something was found.
    pub domain: Domain,
    /// A number from 0 to 1 for each element. For a face or an edge, 0 is for nothing, and 1 for the worst.
    pub values: Vec<f32>,
}

impl Findings {
    /// The faces or the edges where something was found.
    pub fn found(&self) -> impl Iterator<Item = u32> + '_ {
        let values = (0..).zip(&self.values);
        values.filter_map(|(element, value)| (*value > 0.0).then_some(element))
    }

    /// Whether there is a number for each element of a mesh. It may not be so once the mesh changed.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn is_for(&self, mesh: &EditMesh) -> bool {
        mesh.count(self.domain) == self.values.len()
    }
}

/// Any [`MeshCheck`], without knowing its type. Its settings are the values of its fields.
pub trait MeshCheckKind: Send + Sync {
    /// With its id and the types of its settings.
    fn descriptor(&self) -> ComponentDescriptor;

    /// See [`MeshCheck::find`].
    ///
    /// # Arguments
    ///
    /// * `settings` - The settings.
    /// * `mesh` - The mesh, as it is in the world.
    ///
    /// # Errors
    ///
    /// Fails if they are not settings of this check, or if the check fails.
    fn find(&self, settings: &Value, mesh: &EditMesh) -> Result<Findings, OperationError>;
}

struct Kind<T>(PhantomData<fn() -> T>);

impl<T: MeshCheck> MeshCheckKind for Kind<T> {
    fn descriptor(&self) -> ComponentDescriptor {
        ComponentDescriptor::of::<T>()
    }

    fn find(&self, settings: &Value, mesh: &EditMesh) -> Result<Findings, OperationError> {
        let check = component_from::<T>(settings.clone());
        check.map_err(OperationError::new)?.find(mesh)
    }
}

/// Declares something to look for in meshes.
///
/// # Arguments
///
/// * `registrar` - The registrar of the plugin.
pub fn provide_check<T: MeshCheck>(registrar: &mut LogicRegistrar) {
    registrar.provide::<MeshChecks>(Box::new(Kind::<T>(PhantomData)));
}
