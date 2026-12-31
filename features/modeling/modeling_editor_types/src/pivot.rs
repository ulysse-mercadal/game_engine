use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Resource;
use glam::Vec3;
use mesh_tools_types::{Selection, active};

/// The point that what is selected turns and grows around. It is in the session.
#[derive(Resource, Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[resource(id = "modeling.pivot")]
#[reflect(Default)]
pub enum Pivot {
    /// The middle of the vertices or of the objects: where there are more of them, it is closer.
    #[default]
    Middle,
    /// The center of the box around them.
    Box,
    /// The 3D cursor.
    Cursor,
    /// The last one that was selected.
    Active,
    /// Each object, or each piece of the selection of a mesh, turns and grows around its own middle.
    Each,
}

impl Pivot {
    /// Every one, in the order of the list to choose from.
    pub const ALL: [Self; 5] = [
        Self::Middle,
        Self::Active,
        Self::Each,
        Self::Cursor,
        Self::Box,
    ];

    /// The point, for what is at some places. The answer is in the same space as them. It is the middle for
    /// [`Each`](Self::Each), since only the handles are there.
    ///
    /// # Arguments
    ///
    /// * `places` - The places.
    /// * `active` - The one of the last thing that was selected, if there is one.
    /// * `cursor` - Where the 3D cursor is.
    pub fn around(
        self,
        places: impl Iterator<Item = Vec3>,
        active: Option<Vec3>,
        cursor: Vec3,
    ) -> Vec3 {
        let chosen = match self {
            Self::Cursor => Some(cursor),
            Self::Active => active,
            Self::Middle | Self::Box | Self::Each => None,
        };
        if let Some(chosen) = chosen {
            return chosen;
        }
        let start = (Vec3::ZERO, 0.0_f32, Vec3::INFINITY, Vec3::NEG_INFINITY);
        let (sum, count, low, high) = places.fold(start, |(sum, count, low, high), place| {
            (sum + place, count + 1.0, low.min(place), high.max(place))
        });
        match self {
            Self::Box if count > 0.0 => low.midpoint(high),
            _ => sum / count.max(1.0),
        }
    }

    /// The point for what is selected in a mesh, in the space of the mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `selects` - The kind of the elements that the user selects.
    /// * `cursor` - Where the 3D cursor is, from the mesh.
    pub fn in_mesh(self, mesh: &EditMesh, selects: Domain, cursor: Vec3) -> Vec3 {
        let selection = Selection::of(mesh);
        let places = selection.elements(Domain::Vertex);
        let places = places.map(|vertex| mesh.position(vertex));
        self.around(places, active_place(mesh, selects), cursor)
    }
}

/// Where the last selected element of a mesh is, or its middle. `None` if the user picked none.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - The kind of the element.
pub fn active_place(mesh: &EditMesh, domain: Domain) -> Option<Vec3> {
    let element = active(mesh, domain)?;
    Some(match domain {
        Domain::Vertex => mesh.position(element),
        Domain::Edge => {
            let [a, b] = mesh.edges()[element as usize].map(|end| mesh.position(end));
            a.midpoint(b)
        }
        Domain::Face | Domain::Corner => mesh.face_center(element),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_one_gives_its_own_point() {
        let places = [Vec3::ZERO, Vec3::X, Vec3::X, Vec3::X * 4.0];
        let cursor = Vec3::Y;
        let point = |pivot: Pivot, active| pivot.around(places.into_iter(), active, cursor);
        assert_eq!(point(Pivot::Middle, None), Vec3::X * 1.5);
        assert_eq!(point(Pivot::Box, None), Vec3::X * 2.0);
        assert_eq!(point(Pivot::Cursor, None), cursor);
        assert_eq!(point(Pivot::Active, Some(Vec3::Z)), Vec3::Z);
        assert_eq!(point(Pivot::Active, None), Vec3::X * 1.5);
    }
}
