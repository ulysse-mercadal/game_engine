//! Makes a mesh follow the surface of another one.

mod held;

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use held::Held;
use mesh_tools_types::group_weights;
use modeling_types::{Memory, Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct SurfaceDeformPlugin;

export_plugin!(SurfaceDeformPlugin);

impl LogicPlugin for SurfaceDeformPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("surface_deform_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<SurfaceDeform>(registrar);
    }
}

/// Makes a mesh follow the surface of another one, such as clothes on a body that bends.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.surface_deform")]
pub struct SurfaceDeform {
    /// The object with the surface. Nothing changes without one.
    pub object: Option<Entity>,
    /// Where each vertex of the surface was in this mesh when it was bound. Empty while it is not.
    /// `modifier.bind` fills it.
    pub rest: Vec<Vec3>,
    /// How far vertices go, from 0 to 1.
    pub strength: f32,
    /// The group of vertices whose weights say how much each one moves. All of them move if it is
    /// empty or does not exist.
    pub group: String,
    /// What was found the last time, as it is long to compute and the surface often moves.
    #[reflect(ignore)]
    held: Memory<Held>,
}

impl Default for SurfaceDeform {
    fn default() -> Self {
        Self {
            object: None,
            rest: Vec::new(),
            strength: 1.0,
            group: String::new(),
            held: Memory::default(),
        }
    }
}

impl SurfaceDeform {
    /// A modifier that is bound to a surface.
    ///
    /// # Arguments
    ///
    /// * `object` - The object with the surface.
    /// * `rest` - Where its vertices are in the mesh.
    pub fn bound(object: Entity, rest: Vec<Vec3>) -> Self {
        Self {
            object: Some(object),
            rest,
            ..Self::default()
        }
    }
}

impl Modifier for SurfaceDeform {
    fn objects(&self) -> Vec<Entity> {
        self.object.into_iter().collect()
    }

    fn meshes(&self) -> Vec<Entity> {
        self.objects()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let object = self.object.filter(|_| !self.rest.is_empty());
        let Some(object) = object else {
            return Ok(mesh.clone());
        };
        let (Some(surface), Some(place)) = (places.mesh(object), places.get(object)) else {
            let message = "the other object has no mesh that can be used";
            return Err(ModifierError::new(message));
        };
        if surface.positions().len() != self.rest.len() {
            let message = "the surface has other vertices since it was bound: bind it again";
            return Err(ModifierError::new(message));
        }
        let mut now = EditMesh::clone(surface);
        let positions = now.positions_mut().iter_mut();
        positions.for_each(|position| *position = place.transform_point3(*position));
        let is_same = |held: &Held| held.is_for(mesh.positions(), &self.rest);
        let held = self.held.get_or(is_same, || {
            let mut rest = EditMesh::clone(surface);
            rest.positions_mut().copy_from_slice(&self.rest);
            Held::new(mesh.positions(), rest)
        });
        let ends = held.follow(&now);
        let weights = group_weights(mesh, &self.group);
        let mut deformed = mesh.clone();
        let vertices = deformed.positions_mut().iter_mut().zip(ends);
        for ((position, end), weight) in vertices.zip(weights) {
            *position = position.lerp(end, self.strength * weight);
        }
        Ok(deformed)
    }
}
