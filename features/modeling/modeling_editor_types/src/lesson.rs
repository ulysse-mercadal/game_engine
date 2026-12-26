use crate::handle::{Handle, Shape};
use edit_mesh_types::{Domain, EditMesh};
use glam::Vec3;
use mesh_tools_types::Selection;

/// A short example of how to use a tool. The workspace plays it again and again in a corner of the view while the
/// user holds the tool.
///
/// Nothing in it is drawn ahead of time: a mouse pulls one of the handles of the tool, on a small cube, and the
/// operation of the tool really changes this cube.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lesson {
    /// What the user would select.
    pub selects: Domain,
    /// The numbers of what is selected in the [cube](Self::cube).
    pub chosen: &'static [u32],
    /// What the mouse pulls.
    pub grab: Grab,
    /// How far it goes on the screen, to the right then down, in points.
    pub pull: [f32; 2],
    /// What to know, in English and in the order to read it. Each one fits on a line.
    pub lines: &'static [&'static str],
}

/// One of the handles of a tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grab {
    /// The arrow of an axis: X, Y or Z.
    Axis(usize),
    /// The circle or the point that goes anywhere.
    Free,
}

impl Lesson {
    /// The face of the cube that looks up.
    pub const TOP: u32 = 0;

    /// The cube of the example, with what is selected. Its sides are a meter long.
    ///
    /// # Panics
    ///
    /// Never, since the cube is always the same.
    pub fn cube(&self) -> EditMesh {
        let positions = (0..8).map(|index| {
            let side = |axis: u32| (index >> axis & 1) as f32 - 0.5;
            Vec3::new(side(0), side(1), side(2))
        });
        let faces = [
            vec![2, 6, 7, 3],
            vec![0, 1, 5, 4],
            vec![4, 5, 7, 6],
            vec![0, 2, 3, 1],
            vec![1, 3, 7, 5],
            vec![0, 4, 6, 2],
        ];
        let mesh = EditMesh::new(positions.collect(), &faces, &[]);
        let mut mesh = mesh.expect("a cube is a valid mesh");
        let is_chosen = |element| self.chosen.contains(&element);
        Selection::of_elements(&mesh, self.selects, is_chosen).write(&mut mesh);
        mesh
    }
}

impl Grab {
    /// Whether it is this handle.
    ///
    /// # Arguments
    ///
    /// * `handle` - A handle.
    pub fn is(self, handle: &Handle) -> bool {
        let limit = handle.motion.limit;
        match self {
            Self::Axis(axis) => limit.is_some_and(|limit| limit.axis == axis && !limit.is_plane),
            Self::Free => limit.is_none() && !matches!(handle.shape, Shape::Arrow(_)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_of_the_cube_looks_up() {
        let lesson = Lesson {
            selects: Domain::Face,
            chosen: &[Lesson::TOP],
            grab: Grab::Axis(1),
            pull: [0.0, -40.0],
            lines: &[],
        };
        let mesh = lesson.cube();
        let selection = Selection::of(&mesh);
        assert_eq!(selection.elements(Domain::Face).count(), 1);
        assert_eq!(selection.normal(&mesh), Vec3::Y);
        assert_eq!(selection.center(&mesh), Vec3::Y * 0.5);
    }
}
