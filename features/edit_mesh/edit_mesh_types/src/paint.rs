use crate::{Domain, EditMesh, Mix, names};
use glam::{Vec3, Vec4};
use scene_types::{Vertex, color_of};

/// The colors over a mesh, see [`names::COLOR`].
#[derive(Clone, Copy, Debug)]
pub struct Paint<'a> {
    values: &'a [Vec4],
    /// Whether each corner has a color of its own.
    is_by_corner: bool,
}

impl EditMesh {
    /// The colors over the mesh. `None` if there are none.
    pub fn paint(&self) -> Option<Paint<'_>> {
        let by = |domain| self.values::<Vec4>(domain, names::COLOR);
        let corners = by(Domain::Corner).map(|values| (values, true));
        let colors = corners.or_else(|| by(Domain::Vertex).map(|values| (values, false)));
        colors.map(|(values, is_by_corner)| Paint {
            values,
            is_by_corner,
        })
    }
}

impl Paint<'_> {
    /// Whether each corner has a color of its own, for two faces to have different ones at the same vertex.
    pub fn is_by_corner(&self) -> bool {
        self.is_by_corner
    }

    /// The color at a corner of the mesh.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    /// * `vertex` - Its vertex.
    pub fn at(&self, corner: u32, vertex: u32) -> Vec4 {
        match self.is_by_corner {
            true => self.values[corner as usize],
            false => self.values[vertex as usize],
        }
    }

    /// The color of what is made from several corners.
    ///
    /// # Arguments
    ///
    /// * `corners` - These corners.
    /// * `vertices` - The vertices that its own vertex is made from.
    pub fn mixed(&self, corners: &Mix, vertices: &Mix) -> Vec4 {
        let mix = if self.is_by_corner { corners } else { vertices };
        mix.sum(|index| self.values[index])
    }
}

/// What a color does to a vertex that is drawn. Where nothing covers the material, it stays as it is.
///
/// # Arguments
///
/// * `color` - The color, see [`names::COLOR`].
pub fn drawn_color(color: Vec4) -> [u8; 4] {
    let light = color.truncate() + Vec3::splat(1.0 - color.w);
    let [red, green, blue] = color_of(light);
    let [.., last] = Vertex::WHITE;
    [red, green, blue, last]
}
