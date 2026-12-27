//! Shows and lets the user sculpt the details that a mesh keeps on several levels.

use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, LARGEST, Relief};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_levels_types::{Levels, base_of, face_count, with_base};
use modeling_types::{Memory, Modifier, ModifierError, Places, provide_modifier};
use std::sync::Arc;

#[derive(Default)]
struct MultiresolutionPlugin;

export_plugin!(MultiresolutionPlugin);

impl LogicPlugin for MultiresolutionPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("multiresolution_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Multiresolution>(registrar);
    }
}

/// Cuts the faces several times, with the details that the user sculpted on each level. The mesh keeps these levels: a
/// number that is larger than how many there are shows the last one.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "modifier.multiresolution")]
pub struct Multiresolution {
    /// The level that is drawn. 0 for the mesh itself.
    pub levels: u32,
    /// The level that the user sculpts.
    pub sculpt_levels: u32,
    #[reflect(ignore)]
    known: Memory<Levels>,
}

impl Multiresolution {
    /// A modifier that nothing was computed for.
    ///
    /// # Arguments
    ///
    /// * `levels` - The level that is drawn.
    /// * `sculpt_levels` - The level that the user sculpts.
    pub fn new(levels: u32, sculpt_levels: u32) -> Self {
        Self {
            levels,
            sculpt_levels,
            known: Memory::default(),
        }
    }

    /// The levels of a mesh, and the one to use. `None` for the mesh itself.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `wanted` - The level that the user asks for.
    ///
    /// # Errors
    ///
    /// Fails if there would be too many faces.
    fn found(
        &self,
        mesh: &EditMesh,
        wanted: u32,
    ) -> Result<Option<(Arc<Levels>, u32)>, ModifierError> {
        let level = wanted.min(mesh.relief().map_or(0, Relief::level_count));
        if level == 0 {
            return Ok(None);
        }
        if face_count(mesh, level) > LARGEST {
            return Err(ModifierError::too_large());
        }
        let is_right = |known: &Levels| known.count() >= level && known.are_of(mesh);
        let levels = self.known.get_or(is_right, || Levels::new(mesh, level));
        Ok(Some((levels, level)))
    }

    /// A mesh at a level.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh with the details.
    /// * `wanted` - The level.
    ///
    /// # Errors
    ///
    /// Fails if there would be too many faces.
    fn raised(&self, mesh: &EditMesh, wanted: u32) -> Result<EditMesh, ModifierError> {
        Ok(match self.found(mesh, wanted)? {
            Some((levels, level)) => levels.raised(mesh, level),
            None => base_of(mesh),
        })
    }
}

impl Modifier for Multiresolution {
    fn remember(&self, before: &Self) {
        self.known.take_from(&before.known);
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        self.raised(&places.with_details(mesh)?, self.levels)
    }

    fn is_sculpted(&self, mesh: &EditMesh) -> bool {
        mesh.relief().is_some()
    }

    fn to_sculpt(&self, mesh: &EditMesh) -> Result<EditMesh, ModifierError> {
        self.raised(mesh, self.sculpt_levels)
    }

    fn without_details(&self, mesh: &EditMesh) -> Result<Option<EditMesh>, ModifierError> {
        let found = self.found(mesh, self.sculpt_levels)?;
        Ok(found.map(|(levels, level)| levels.raised(&mesh.without_relief(), level)))
    }

    fn sculpted(&self, mesh: &EditMesh, sculpted: &EditMesh) -> Result<EditMesh, ModifierError> {
        let found = self.found(mesh, self.sculpt_levels)?;
        let is_same = match &found {
            Some((levels, level)) => levels.have_faces_of(*level, sculpted),
            None => mesh.has_same_faces(sculpted),
        };
        if !is_same {
            let reason = "the faces cannot change with several levels";
            return Err(ModifierError::new(reason));
        }
        Ok(match found {
            Some((levels, level)) => levels.sculpted(mesh, level, sculpted),
            None => with_base(mesh, sculpted),
        })
    }
}
