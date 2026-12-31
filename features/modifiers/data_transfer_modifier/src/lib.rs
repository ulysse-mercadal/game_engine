//! Copies what the elements of another mesh have.

mod links;
mod sources;

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Affine3A;
use links::Links;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};
use sources::Sources;

#[derive(Default)]
struct DataTransferPlugin;

export_plugin!(DataTransferPlugin);

impl LogicPlugin for DataTransferPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("data_transfer_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<DataTransfer>(registrar);
    }
}

/// Copies what the vertices, the edges and the faces of another object have: its weights, its texture
/// coordinates, the directions that light sees, and the marks of its edges.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.data_transfer")]
pub struct DataTransfer {
    /// The object to copy from. Nothing changes without one.
    pub object: Option<Entity>,
    /// How to find what matches in the other mesh.
    pub matches: Match,
    /// Only copies from what is closer than this, in the space of the mesh. The elements with the same
    /// number are never too far.
    pub farthest: Option<f32>,
    /// Compares where the meshes are in the scene. Without it, both are as if they were at the same place.
    pub uses_place: bool,
    /// Copies the groups of vertices, with their weights. Those that have the same name are replaced.
    pub weights: bool,
    /// Copies the texture coordinates.
    pub uvs: bool,
    /// Copies the directions that light sees.
    pub normals: bool,
    /// Copies which faces are smooth.
    pub smooth_faces: bool,
    /// Copies the edges where the texture is cut.
    pub seams: bool,
    /// Copies the edges that are sharp for the light.
    pub sharp_edges: bool,
    /// Copies the creases of edges and vertices.
    pub creases: bool,
    /// Copies the weights of edges for bevels.
    pub bevel_weights: bool,
    /// How the copied numbers go with the ones of this mesh. Marks, such as seams, always replace them.
    pub mixing: Mixing,
    /// How far values go to the new ones, from 0 to 1. A yes or a no changes from the half.
    pub strength: f32,
    /// The group of vertices whose weights say how much each one changes. All of them change if it is
    /// empty or does not exist.
    pub group: String,
}

/// How to find an element in another mesh.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Match {
    /// The one that has the same number. Both meshes need as many.
    Number,
    /// The closest one.
    Nearest,
    /// What is between the elements of the closest face, at the closest place.
    #[default]
    Surface,
}

/// How a number goes with another one.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mixing {
    #[default]
    /// The copied one.
    Replace,
    /// The sum of both.
    Add,
    /// The one of this mesh without the copied one.
    Subtract,
    /// One times the other.
    Multiply,
}

impl Default for DataTransfer {
    fn default() -> Self {
        Self {
            object: None,
            matches: Match::default(),
            farthest: None,
            uses_place: true,
            weights: false,
            uvs: false,
            normals: false,
            smooth_faces: false,
            seams: false,
            sharp_edges: false,
            creases: false,
            bevel_weights: false,
            mixing: Mixing::default(),
            strength: 1.0,
            group: String::new(),
        }
    }
}

impl Modifier for DataTransfer {
    fn objects(&self) -> Vec<Entity> {
        self.object.into_iter().collect()
    }

    fn meshes(&self) -> Vec<Entity> {
        self.objects()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let Some(object) = self.object else {
            return Ok(mesh.clone());
        };
        let (other, place) = places.followed(object)?;
        let other = match self.uses_place {
            true => other.placed(place),
            false => other.placed(Affine3A::IDENTITY),
        };
        let is_turned = self.uses_place && place.matrix3.determinant() < 0.0;
        let links = Links::new(mesh, &other, self.matches, self.farthest, is_turned);
        Sources::new(self, mesh, &other, &links).copy()
    }
}
