//! The loop that a tool would cut through the edge under the mouse, before the user presses it.

use crate::operations::Choice;
use crate::pick::{Cage, Picker};
use crate::state::Edited;
use edit_mesh_types::{Domain, EditMesh, Topology};
use editor_api::egui::Ui;
use engine_api::ecs::{Resource, Value};
use mesh_tools_types::edge_ring;
use modeling_editor_types::{MotionHandle, Sketch};
use scene_editor_types::ToolContext;
use std::collections::HashMap;
use std::sync::Arc;

/// What was found in the last frames. Going through a large mesh at each frame would be slow. It is in the
/// session.
#[derive(Resource)]
#[resource(id = "modeling_editor.aimed")]
pub struct Aimed {
    mesh: Arc<EditMesh>,
    topology: Topology,
    /// The last edge, with the edges that the loop crosses with it.
    ring: Option<(u32, Vec<Crossed>)>,
}

/// Two edges of a face that a loop goes through. Both have their ends in the same order around the loop.
type Crossed = [[u32; 2]; 2];

/// Shows the lines that an operation would add if the user clicked. Does nothing for one that does not go
/// [along an edge](MotionHandle::AlongEdge).
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `cage` - What the mouse can touch.
/// * `sees_through` - Whether what is behind the mesh can be found.
/// * `edited` - The mesh that the user changes.
/// * `held` - The operation.
pub fn show_aimed(
    ui: &Ui,
    ctx: &mut ToolContext,
    cage: &mut Cage,
    sees_through: bool,
    edited: &Edited,
    held: &Choice,
) {
    let known = ctx.session.remove::<Aimed>();
    if held.entry.handle != Some(MotionHandle::AlongEdge) {
        return;
    }
    let known = known.filter(|known| Arc::ptr_eq(&known.mesh, &edited.mesh));
    let mut aimed = known.unwrap_or_else(|| Aimed {
        mesh: edited.mesh.clone(),
        topology: Topology::new(&edited.mesh),
        ring: None,
    });
    let picker = Picker::new(cage, edited, ctx.projection, sees_through);
    let pointer = ctx.view.hover_pos();
    let edge = pointer.and_then(|pointer| picker.at(Domain::Edge, pointer));
    let settings = held.settings(ctx.world, None);
    if let Some((edge, settings)) = edge.zip(settings) {
        let places = places(&settings);
        let on_screen = |[from, to]: Crossed, part: f32| {
            let place = |ends: [u32; 2]| {
                let [start, end] = ends.map(|end| edited.mesh.position(end));
                edited.place.transform_point3(start.lerp(end, part))
            };
            ctx.projection.line([from, to].map(place))
        };
        let crossed = aimed.crossed(edge).iter();
        let lines = crossed.flat_map(|crossed| {
            let lines = places.iter().map(|part| on_screen(*crossed, *part));
            lines.flatten()
        });
        let lines: Vec<_> = lines.collect();
        Sketch::new(ui, ctx, Sketch::DRAWN).lines(&lines);
    }
    ctx.session.insert(aimed);
}

impl Aimed {
    /// What the loop of an edge goes through.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn crossed(&mut self, edge: u32) -> &[Crossed] {
        let known = self.ring.take().filter(|(of, _)| *of == edge);
        let ring = known.unwrap_or_else(|| (edge, crossed(&self.mesh, &self.topology, edge)));
        &self.ring.insert(ring).1
    }
}

/// What the loop of an edge goes through, face by face.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `edge` - The edge.
fn crossed(mesh: &EditMesh, topology: &Topology, edge: u32) -> Vec<Crossed> {
    let ring: HashMap<_, _> = edge_ring(mesh, topology, edge).into_iter().collect();
    let ends = |edge: u32| {
        let [start, end] = mesh.edges()[edge as usize];
        let is_flipped = ring.get(&edge)?;
        Some(if *is_flipped {
            [end, start]
        } else {
            [start, end]
        })
    };
    let corners = ring.keys().flat_map(|edge| topology.edge_corners(*edge));
    let corners = corners.filter(|corner| mesh.face(topology.corner_face(**corner)).len() == 4);
    let pairs = corners.map(|corner| {
        let across = topology.next(topology.next(*corner));
        [*corner, across].map(|corner| mesh.corner_edge(corner))
    });
    let pairs = pairs.filter(|[edge, other]| edge < other);
    let crossed = pairs.filter_map(|[edge, other]| Some([ends(edge)?, ends(other)?]));
    crossed.collect()
}

/// Where the lines go on the edges, from 0 to 1.
///
/// # Arguments
///
/// * `settings` - The settings of the operation.
fn places(settings: &Value) -> Vec<f32> {
    let number = |name| settings.get(name).and_then(Value::as_f64);
    let cuts = number("cuts").unwrap_or(1.0) as u32;
    let slide = number("slide").unwrap_or(0.0) as f32;
    let place = |cut: u32| (cut as f32 + slide) / (cuts + 1) as f32;
    (1..=cuts).map(place).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use modeling_editor_types::Lesson;

    #[test]
    fn a_loop_goes_around_a_cube() {
        let mesh = Lesson::PLAIN.cube();
        let topology = Topology::new(&mesh);
        for edge in 0..12 {
            let crossed = crossed(&mesh, &topology, edge);
            assert_eq!(crossed.len(), 4);
            let ways = crossed.iter().flatten().map(|ends| {
                let [start, end] = ends.map(|end| mesh.position(end));
                end - start
            });
            let ways: Vec<_> = ways.collect();
            assert!(ways.iter().all(|way| *way == ways[0]));
        }
    }
}
