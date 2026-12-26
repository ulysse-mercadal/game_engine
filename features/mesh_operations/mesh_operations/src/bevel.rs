use crate::common::{agreeing, selected, with_selection};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use mesh_tools_types::{Bevel, BevelTarget, Selection, bevel};
use modeling_types::{Gesture, Operation, OperationError};

/// Cuts the selected edges, to make them round.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.bevel_edges")]
pub struct BevelEdges {
    /// The size of the cut, in meters.
    pub width: f32,
    /// What `width` measures.
    pub measured: BevelWidth,
    /// How many faces there are across the cut.
    pub segments: u32,
    /// 0.5 is round, 0.25 flat.
    pub profile: f32,
    /// Stops before faces go over each other.
    pub clamps: bool,
}

/// What the width of a bevel measures.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum BevelWidth {
    /// From the old edge to the new ones, along the faces.
    #[default]
    Offset,
    /// From one new edge to the other, straight across the cut.
    Width,
    /// From the old edge to the middle of a flat cut.
    Depth,
}

impl BevelWidth {
    /// How far the new edges are from the old one, for a size of 1.
    ///
    /// # Arguments
    ///
    /// * `agreement` - The cosine of the angle between the normals of both faces.
    fn offset(self, agreement: f32) -> f32 {
        /// Edges that are folded back have no width.
        const LEAST: f32 = 0.05;
        /// Flatter edges have no depth: they are not cut.
        const FLAT: f32 = 0.999;
        let of_half = |cosine: f32| (cosine / 2.0).max(0.0).sqrt().max(LEAST);
        match self {
            Self::Offset => 1.0,
            Self::Width => 0.5 / of_half(1.0 + agreement),
            Self::Depth if agreement > FLAT => 0.0,
            Self::Depth => 1.0 / of_half(1.0 - agreement),
        }
    }
}

/// Cuts the selected corners.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.bevel_vertices")]
pub struct BevelVertices {
    /// How far the cut goes from the old place, in meters.
    pub width: f32,
    /// How many faces there are across the cut.
    pub segments: u32,
    /// 0.5 is round, 0.25 flat.
    pub profile: f32,
    /// Stops before faces go over each other.
    pub clamps: bool,
}

impl Default for BevelEdges {
    fn default() -> Self {
        Self {
            width: 0.0,
            measured: BevelWidth::Offset,
            segments: 1,
            profile: 0.5,
            clamps: true,
        }
    }
}

impl Default for BevelVertices {
    fn default() -> Self {
        Self {
            width: 0.0,
            segments: 1,
            profile: 0.5,
            clamps: true,
        }
    }
}

/// Replaces edges or vertices by new faces, and selects these. If there are none, what
/// was selected stays.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `settings` - The settings.
/// * `weight` - Gives for each edge, or each vertex, the part of the width that it gets.
fn cut(
    mesh: &EditMesh,
    settings: &Bevel,
    weight: impl Fn(u32) -> f32,
) -> Result<EditMesh, OperationError> {
    let beveled = bevel(mesh, settings, weight).ok_or_else(OperationError::too_large)?;
    let (mesh, first) = (beveled.mesh, beveled.first_new_face);
    if first as usize == mesh.count(Domain::Face) {
        return Ok(agreeing(mesh));
    }
    let selection = Selection::of_faces(&mesh, |face| face >= first);
    Ok(with_selection(mesh, &selection))
}

/// The wheel adds segments.
///
/// # Arguments
///
/// * `start` - How many segments there were.
/// * `gesture` - What the user did.
fn segments(start: u32, gesture: &Gesture) -> u32 {
    start.saturating_add_signed(gesture.scrolled).clamp(1, 100)
}

impl Operation for BevelEdges {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            width: gesture.size(),
            segments: segments(self.segments, gesture),
            ..self.clone()
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        if !selection.edges.contains(&true) {
            return Err(OperationError::new("no edge is selected"));
        }
        let settings = Bevel {
            target: BevelTarget::Edges,
            width: self.width,
            segments: self.segments.clamp(1, 100),
            profile: self.profile,
            is_clamped: self.clamps,
        };
        let topology = Topology::new(mesh);
        let weight = |edge| match topology.edge_corners(edge) {
            [a, b] if selection.edges[edge as usize] => {
                let normals = [a, b].map(|it| mesh.face_normal(topology.corner_face(*it)));
                self.measured.offset(normals[0].dot(normals[1]))
            }
            _ => 0.0,
        };
        cut(mesh, &settings, weight)
    }
}

impl Operation for BevelVertices {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            width: gesture.size(),
            segments: segments(self.segments, gesture),
            ..self.clone()
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let settings = Bevel {
            target: BevelTarget::Vertices,
            width: self.width,
            segments: self.segments.clamp(1, 100),
            profile: self.profile,
            is_clamped: self.clamps,
        };
        let weight = |vertex| f32::from(selection.vertices[vertex as usize]);
        cut(mesh, &settings, weight)
    }
}
