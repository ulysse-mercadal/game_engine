//! Makes the surface of a mesh again from small cubes.

mod cells;
mod samples;

use bevy_reflect::Reflect;
use cells::Cells;
use edit_mesh_types::{Domain, EditMesh, names};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::{CrossedLines, Kept, flatten, parts};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};
use samples::Samples;
use std::collections::HashMap;

#[derive(Default)]
struct RemeshPlugin;

export_plugin!(RemeshPlugin);

impl LogicPlugin for RemeshPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("remesh_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Remesh>(registrar);
    }
}

/// Makes the surface of a mesh again from small cubes of the same size. The mesh needs a volume: its holes are
/// closed as well as they can be, and what is inside of it is gone. The new mesh has no texture coordinates.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.remesh")]
pub struct Remesh {
    /// What the new surface looks like.
    pub shape: Shape,
    /// The size of a cube, in the space of the mesh.
    pub size: f32,
    /// How well corners stay sharp, from 0 to 1. Only for a sharp shape.
    pub sharpness: f32,
    /// Makes a single face of those that are in the same plane, up to this angle in radians. All the faces are
    /// as small without it.
    pub flattens: Option<f32>,
    /// Removes the separate parts that have fewer faces than this, compared to the largest one: from 0 to 1.
    /// All of them stay without it.
    pub smallest_part: Option<f32>,
    /// Makes the light smooth on the new faces.
    pub is_smooth: bool,
}

/// How a surface is made from cubes.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    /// The sides of the cubes.
    Blocks,
    /// Goes through the middle of the cubes, without corners.
    #[default]
    Smooth,
    /// Looks for the corners and the edges of the mesh.
    Sharp,
}

impl Default for Remesh {
    fn default() -> Self {
        Self {
            shape: Shape::default(),
            size: 0.1,
            sharpness: 1.0,
            flattens: None,
            smallest_part: None,
            is_smooth: false,
        }
    }
}

impl Modifier for Remesh {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        if mesh.count(Domain::Face) == 0 {
            return Ok(mesh.clone());
        }
        let samples = Samples::new(mesh, self.size)?;
        let mut made = Cells::new(mesh, &samples, self).surface()?;
        if let Some(smallest) = self.smallest_part {
            made = large_parts(&made, smallest);
        }
        if let Some(angle) = self.flattens {
            made = flatten(&made, angle.max(0.0), CrossedLines::default(), |_, _| true);
        }
        let faces = made.values_mut::<bool>(Domain::Face, names::SMOOTH);
        faces.fill(self.is_smooth);
        Ok(made)
    }
}

/// The mesh without its small separate parts.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `smallest` - How many faces a part needs, compared to the one that has the most.
fn large_parts(mesh: &EditMesh, smallest: f32) -> EditMesh {
    let parts = parts(mesh);
    let part_of = |vertices: &mut dyn Iterator<Item = u32>| {
        vertices.next().map_or(0, |vertex| parts[vertex as usize])
    };
    let mut counts: HashMap<u32, usize> = HashMap::new();
    for face in mesh.faces() {
        *counts.entry(part_of(&mut face.vertices())).or_default() += 1;
    }
    let most = counts.values().max().copied().unwrap_or_default();
    let stays = |part: u32| {
        let count = counts.get(&part).copied().unwrap_or_default();
        count == most || count as f32 >= smallest * most as f32
    };
    let kept = Kept {
        vertices: vec![false; mesh.count(Domain::Vertex)],
        edges: vec![false; mesh.count(Domain::Edge)],
        faces: mesh
            .faces()
            .map(|face| stays(part_of(&mut face.vertices())))
            .collect(),
    };
    kept.with_needs(mesh).of(mesh)
}
