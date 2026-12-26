use crate::DrawnValues;
use edit_mesh_types::{Domain, EditMesh, names};
use engine_api::ecs::{Entity, Resource};
use std::sync::Arc;

/// The groups of faces that a view of the editor shows, for the passes that draw them. They are in the settings of the
/// view.
#[derive(Resource, Clone, Debug)]
#[resource(id = "sculpt.shown_groups")]
pub struct ShownGroups {
    pub object: Entity,
    /// The [color](group_color) of each triangle that is drawn.
    pub meshes: Arc<Vec<DrawnValues<[u8; 4]>>>,
}

/// The group of each face of a mesh. Those of 0 are in none.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn groups_of(mesh: &EditMesh) -> Vec<i32> {
    let groups = mesh.values(Domain::Face, names::GROUP);
    groups.map_or_else(|| vec![0; mesh.count(Domain::Face)], <[i32]>::to_vec)
}

/// The number of a group that a mesh does not have yet.
///
/// # Arguments
///
/// * `groups` - The group of each face.
pub fn new_group(groups: &[i32]) -> i32 {
    let last = groups.iter().copied().max().unwrap_or(0);
    last.max(0).saturating_add(1)
}

/// The color of a group, as red, green, blue and 255. It is light, since the surface is multiplied by it. Faces that are
/// in no group are white.
///
/// # Arguments
///
/// * `group` - The number of the group.
pub fn group_color(group: i32) -> [u8; 4] {
    /// Follows each hue by one that is far from those before.
    const GOLDEN: f32 = 0.618_034;
    /// How much of the light the darkest of the three colors keeps.
    const LIGHTEST: f32 = 0.35;
    if group <= 0 {
        return [255; 4];
    }
    let hue = (group % 4096) as f32 * GOLDEN;
    let light = |shift: f32| {
        let place = (hue + shift).fract() * 6.0;
        let share = ((place - 3.0).abs() - 1.0).clamp(0.0, 1.0);
        ((LIGHTEST + (1.0 - LIGHTEST) * share) * 255.0).round() as u8
    };
    [light(0.0), light(2.0 / 3.0), light(1.0 / 3.0), 255]
}
