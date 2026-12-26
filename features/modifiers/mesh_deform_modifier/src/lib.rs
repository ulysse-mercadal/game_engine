//! Deforms a mesh with a simpler one around it.

mod links;

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use links::Links;
use mesh_tools_types::group_weights;
use modeling_types::{Memory, Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct MeshDeformPlugin;

export_plugin!(MeshDeformPlugin);

impl LogicPlugin for MeshDeformPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("mesh_deform_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<MeshDeform>(registrar);
    }
}

/// Deforms a mesh with any closed mesh around it, such as a simple shape that is easy to pose.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.mesh_deform")]
pub struct MeshDeform {
    /// The object with the mesh around this one. Nothing changes without one.
    pub cage: Option<Entity>,
    /// Where each vertex of the cage was in this mesh when it was bound. Empty while it is not.
    /// `modifier.bind` fills it.
    pub rest: Vec<Vec3>,
    /// How far vertices go, from 0 to 1.
    pub strength: f32,
    /// The group of vertices whose weights say how much each one moves. All of them move if it is
    /// empty or does not exist.
    pub group: String,
    /// What was found the last time, as it is long to compute and the cage often moves.
    #[reflect(ignore)]
    links: Memory<Links>,
}

impl Default for MeshDeform {
    fn default() -> Self {
        Self {
            cage: None,
            rest: Vec::new(),
            strength: 1.0,
            group: String::new(),
            links: Memory::default(),
        }
    }
}

impl MeshDeform {
    /// A modifier that is bound to a cage.
    ///
    /// # Arguments
    ///
    /// * `cage` - The object with the cage.
    /// * `rest` - Where its vertices are in the mesh.
    pub fn bound(cage: Entity, rest: Vec<Vec3>) -> Self {
        Self {
            cage: Some(cage),
            rest,
            ..Self::default()
        }
    }
}

impl Modifier for MeshDeform {
    fn objects(&self) -> Vec<Entity> {
        self.cage.into_iter().collect()
    }

    fn meshes(&self) -> Vec<Entity> {
        self.objects()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let object = self.cage.filter(|_| !self.rest.is_empty());
        let Some(object) = object else {
            return Ok(mesh.clone());
        };
        let (Some(cage), Some(place)) = (places.mesh(object), places.get(object)) else {
            let message = "the other object has no mesh that can be used";
            return Err(ModifierError::new(message));
        };
        if cage.positions().len() != self.rest.len() {
            let message = "the cage has other vertices since it was bound: bind it again";
            return Err(ModifierError::new(message));
        }
        let is_same = |links: &Links| links.is_for(mesh.positions(), &self.rest);
        let links = self.links.get_or(is_same, || {
            let mut rest = EditMesh::clone(cage);
            rest.positions_mut().copy_from_slice(&self.rest);
            Links::new(mesh.positions(), &rest)
        });
        let now = cage
            .positions()
            .iter()
            .map(|it| place.transform_point3(*it));
        let moves = now.zip(&self.rest).map(|(now, rest)| now - *rest);
        let moves: Vec<_> = moves.collect();
        let weights = group_weights(mesh, &self.group);
        let mut deformed = mesh.clone();
        let vertices = deformed.positions_mut().iter_mut().enumerate();
        for (vertex, position) in vertices {
            *position += links.mix(vertex, &moves) * self.strength * weights[vertex];
        }
        Ok(deformed)
    }
}
