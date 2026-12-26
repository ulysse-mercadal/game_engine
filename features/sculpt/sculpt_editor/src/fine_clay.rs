use edit_mesh_types::EditMesh;
use editor_api::WorldView;
use engine_api::ecs::Entity;
use mesh_detail_types::Detail;
use modeling_types::{ModifiedMeshes, MoveDrawn, SculptLook};
use sculpt_types::{
    DabPlace, DrawnSource, DrawnValues, FineDrawn, FineSurface, SculptStroke, SculptSurface,
};
use std::sync::Arc;

/// A surface whose faces are cut and merged by a stroke, with what is drawn for it. It only lives for that stroke.
pub struct FineClay {
    pub surface: FineSurface,
    drawn: FineDrawn,
    /// The triangles that changed and are not drawn yet.
    changed: Vec<u32>,
    /// What the mesh is after the stroke. `None` until it is over.
    pub made: Option<Arc<EditMesh>>,
}

impl FineClay {
    /// Makes one from what is drawn for an object. Returns it with what to draw instead. `None` if nothing is
    /// drawn for the object.
    ///
    /// # Arguments
    ///
    /// * `surface` - The one of the object.
    /// * `world` - The scene.
    /// * `object` - What the user sculpts.
    pub fn new(
        surface: &SculptSurface,
        world: WorldView,
        object: Entity,
    ) -> Option<(Self, MoveDrawn)> {
        let modified = world.resource::<ModifiedMeshes>()?;
        let modified = modified.0.get(&object)?.clone();
        let parts = modified.corners.iter().zip(modified.faces.values());
        let parts = parts.map(|((name, corners), faces)| {
            let source = DrawnSource { corners, faces };
            (name.clone(), source)
        });
        let parts: Vec<_> = parts.collect();
        let surface = FineSurface::new(surface);
        let (drawn, meshes) = FineDrawn::new(&surface, &parts);
        let fine = Self {
            surface,
            drawn,
            changed: Vec::new(),
            made: None,
        };
        let look = SculptLook::Moving;
        Some((fine, MoveDrawn { meshes, look }))
    }

    /// Touches the surface.
    ///
    /// # Arguments
    ///
    /// * `stroke` - What the user does.
    /// * `first` - The surface before the stroke.
    /// * `place` - Where the brush is.
    /// * `detail` - How large the triangles have to be.
    pub fn touch(
        &mut self,
        stroke: &mut SculptStroke,
        first: &SculptSurface,
        place: DabPlace,
        detail: &Detail,
    ) {
        let changed = stroke.touch_fine(first, &mut self.surface, place, detail);
        self.changed.extend(changed);
    }

    /// Does what is left once the user releases the brush.
    ///
    /// # Arguments
    ///
    /// * `stroke` - What the user did.
    /// * `first` - The surface before the stroke.
    /// * `detail` - How large the triangles have to be.
    pub fn end(&mut self, stroke: &mut SculptStroke, first: &SculptSurface, detail: &Detail) {
        let changed = stroke.end_fine(first, &mut self.surface, detail);
        self.changed.extend(changed);
    }

    /// What to change in what is drawn since the last time. `None` if nothing changed.
    pub fn redraw(&mut self) -> Option<MoveDrawn> {
        let changed = std::mem::take(&mut self.changed);
        (!changed.is_empty()).then(|| MoveDrawn {
            meshes: self.drawn.redraw(&self.surface, changed),
            look: SculptLook::Moving,
        })
    }

    /// The mask of each mesh that is drawn. None if nothing is protected.
    pub fn masks(&self) -> &Arc<Vec<DrawnValues<f32>>> {
        self.drawn.masks()
    }

    /// The colors of the groups of each mesh that is drawn. None if no face is in a group.
    pub fn groups(&self) -> &Arc<Vec<DrawnValues<[u8; 4]>>> {
        self.drawn.groups()
    }

    /// The mesh that it is now.
    pub fn mesh(&self) -> EditMesh {
        self.surface.mesh()
    }
}
