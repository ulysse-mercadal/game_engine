//! Makes a mesh lighter, with a shape that stays as close as it can.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::{CrossedLines, collapse, flatten};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct DecimatePlugin;

export_plugin!(DecimatePlugin);

impl LogicPlugin for DecimatePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("decimate_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Decimate>(registrar);
    }
}

/// [`Method::Collapse`] refuses meshes with fewer faces: almost nothing would be left.
const FEWEST_FACES: usize = 4;

/// Removes faces where they are the least useful.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.decimate")]
pub struct Decimate {
    /// How faces are removed.
    pub method: Method,
    /// How many triangles are left for [`Method::Collapse`], from 0 to 1.
    pub ratio: f32,
    /// Leaves only triangles after [`Method::Collapse`].
    pub triangulate: bool,
    /// The largest angle between faces that become one with [`Method::Planar`], in radians.
    pub angle: f32,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    /// Makes edges shorter until they are gone, those that matter the least first.
    #[default]
    Collapse,
    /// Makes one face of those that are almost flat together.
    Planar,
}

impl Default for Decimate {
    fn default() -> Self {
        Self {
            method: Method::default(),
            ratio: 0.5,
            triangulate: false,
            angle: 5_f32.to_radians(),
        }
    }
}

impl Modifier for Decimate {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let is_small = mesh.count(Domain::Face) < FEWEST_FACES;
        if self.method == Method::Collapse && is_small && self.ratio < 1.0 {
            return Err(ModifierError::new("the mesh needs more than three faces"));
        }
        Ok(match self.method {
            Method::Collapse => {
                let ratio = self.ratio.clamp(0.0, 1.0);
                collapse(mesh, ratio, self.triangulate, |_| true)
            }
            Method::Planar => flatten(mesh, self.angle, CrossedLines::default(), |_, _| true),
        })
    }
}
