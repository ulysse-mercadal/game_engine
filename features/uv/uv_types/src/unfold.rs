use crate::islands::is_same_place;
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
/// a seam are cut where they turn, or stay as they are if they have pins. Islands with pins stay
/// where these are. A single one does not tell the size, so the island keeps the one it had. So do pins at the
/// same place, such as a point on a seam: only one of them stays.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `map` - The attribute that has the texture coordinates.
/// * `faces` - The faces to work on. The others are left alone.
/// * `unfolding` - How to lay the surface flat, and to arrange its parts.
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
        let pins = pins_of(&chart, &uvs, pinned);
        if chart.border().is_empty() {
            if !pins.is_empty() {
                continue;
            }
            let angle = CUT_ANGLE.to_radians();
            project_smart(mesh, &topology, &mut uvs, &island, angle);
            free.extend(island);
            continue;
        }
        let mut places = lay(&chart, &pins);
        if let (1, Some((pin, _))) = (pins.len(), pins.first_key_value()) {
            keep_size(&chart, &uvs, &mut places, *pin);
        }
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

/// The points of a chart that the user pinned, with their places. There is only one if they are all at the
/// same place: the whole chart would shrink there to keep the others.
///
/// # Arguments
///
/// * `chart` - A surface in one piece, as it is cut.
/// * `uvs` - The texture coordinates of every corner of the mesh.
/// * `pinned` - Whether each corner of the mesh is pinned.
fn pins_of(chart: &Chart, uvs: &[Vec2], pinned: Option<&[bool]>) -> Pins {
    let Some(pinned) = pinned else {
        return Pins::new();
    };
    let corners = chart.corners.iter();
    let corners = corners.filter(|(corner, _)| pinned[*corner as usize]);
    let mut pins: Pins = corners
        .map(|(corner, point)| (*point, uvs[*corner as usize]))
        .collect();
    let first = pins.first_key_value().map(|(point, uv)| (*point, *uv));
    if let Some((point, uv)) = first
        && pins.values().all(|other| is_same_place(uv, *other))
    {
        pins = Pins::from([(point, uv)]);
    }
    pins
}

/// Turns and resizes an island around its pin, for it to be as close as possible to what it was.
/// An island that had no size gets the one of the image.
///
/// # Arguments
///
/// * `chart` - A surface in one piece, as it is cut.
/// * `uvs` - The texture coordinates of every corner of the mesh.
/// * `places` - Where the points of the chart are.
/// * `pin` - The number of the point that stays.
fn keep_size(chart: &Chart, uvs: &[Vec2], places: &mut [Vec2], pin: u32) {
    let center = places[pin as usize];
    let mut change = Vec2::ZERO;
    let mut size = 0.0;
    for (corner, point) in &chart.corners {
        let after = places[*point as usize] - center;
        let before = uvs[*corner as usize] - center;
        change += Vec2::new(after.dot(before), after.perp_dot(before));
        size += after.length_squared();
    }
    change /= size;
    if !change.is_finite() || change.length() < 1e-6 {
        let far = places
            .iter()
            .map(|place| (*place - center).abs().max_element());
        change = Vec2::X / far.fold(f32::MIN_POSITIVE, f32::max);
    }
    for place in places {
        *place = center + change.rotate(*place - center);
    }
}
