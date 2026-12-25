use crate::{
    Chart, Packing, Pins, conformal, even, islands_of_seams, names, pack_map, project_smart,
};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::Vec2;

/// Where a closed surface without seams is cut: a cube becomes six squares.
const CUT_ANGLE: f32 = 66.0;

/// How a surface is laid flat.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    /// Angles are kept: squares stay squares.
    #[default]
    Conformal,
    /// The image is as large everywhere.
    Even,
}

/// How to unfold faces.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Unfolding {
    pub method: Method,
    pub packing: Packing,
}

/// Lays faces flat, cut along the seams, and arranges them in the image. Closed surfaces without
/// a seam are cut where they turn. Islands with two pins or more stay where these are.
pub fn unfold(mesh: &mut EditMesh, map: &str, faces: &[u32], unfolding: &Unfolding) {
    let topology = Topology::new(mesh);
    let mut uvs = mesh.values_mut::<Vec2>(Domain::Corner, map).to_vec();
    let pinned = mesh.values::<bool>(Domain::Corner, names::PINNED);
    let lay = match unfolding.method {
        Method::Conformal => conformal,
        Method::Even => even,
    };
    let mut free = Vec::new();
    for island in islands_of_seams(mesh, &topology, faces) {
        let chart = Chart::new(mesh, &topology, &island);
        if chart.border().is_empty() {
            let angle = CUT_ANGLE.to_radians();
            project_smart(mesh, &topology, &mut uvs, &island, angle);
            free.extend(island);
            continue;
        }
        let pins = chart
            .corners
            .iter()
            .filter(|(corner, _)| pinned.is_some_and(|pinned| pinned[*corner as usize]));
        let pins: Pins = pins
            .map(|(corner, point)| (*point, uvs[*corner as usize]))
            .collect();
        let places = lay(&chart, &pins);
        for (corner, point) in &chart.corners {
            uvs[*corner as usize] = places[*point as usize];
        }
        if pins.is_empty() {
            free.extend(island);
        }
    }
    pack_map(mesh, &topology, &mut uvs, &free, &unfolding.packing);
    mesh.values_mut::<Vec2>(Domain::Corner, map)
        .copy_from_slice(&uvs);
}
