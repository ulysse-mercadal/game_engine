use crate::handle::{Handle, Shape};
use edit_mesh_types::{Domain, EditMesh};
use editor_api::egui::Key;
use editor_api::ui_kit::{KeyHelp, KeyPart};
use engine_api::ecs::Value;
use glam::Vec3;
use mesh_tools_types::Selection;
use std::collections::HashMap;

/// A short example of how to use a tool. The workspace plays it again and again in a corner of the view while the
/// user holds the tool.
///
/// Nothing in it is drawn ahead of time: a mouse pulls one of the handles of the tool, on a small cube, and the
/// operation of the tool really changes this cube.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lesson {
    /// What the user would select.
    pub selects: Domain,
    /// How many pieces each side of the [cube](Self::cube) is cut into.
    pub pieces: u32,
    /// Whether the top of the cube is missing.
    pub is_open: bool,
    /// Two opposite corners of a box. What is entirely in it is selected.
    pub chosen: [[f32; 3]; 2],
    /// Where the [cursor](crate::Cursor) is, for a tool that works around it.
    pub cursor: Option<[f32; 3]>,
    /// How much room the picture leaves above the cube, in meters.
    pub room: f32,
    /// What the mouse pulls.
    pub grab: Grab,
    /// How far it goes on the screen, to the right then down, in points.
    pub pull: [f32; 2],
    /// What the tool does, in a few words, in English.
    pub purpose: &'static str,
    /// The keys that count while the user holds the tool, but not how to click or drag. The last one ends what goes on.
    pub keys: &'static [KeyHelp],
}

/// What the line of an example gives to its tool.
#[derive(Clone, Debug, PartialEq)]
pub enum Drawn {
    /// The settings of the operation of the tool.
    Settings(Value),
    /// What the user reads beside the mouse, for a tool that changes nothing.
    Text(String),
    /// The mesh that replaces the cube.
    Mesh(EditMesh),
    /// What there is of a line that the tool draws or erases. It stays once the mouse is released.
    Line(Vec<Vec3>),
}

/// One of the handles of a tool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    /// The handle that is held to an axis: X, Y or Z.
    Axis(usize),
    /// The circle or the point that goes anywhere.
    Free,
    /// The edge that the operation [targets](crate::Target::Edge): the one whose middle is there.
    Edge([f32; 3]),
    /// Nothing: the mouse draws a line through these places, or only clicks if there is one. The tool tells what it
    /// gives [from it](crate::MeshTool::drawn).
    Line {
        places: &'static [[f32; 3]],
        /// Whether the button stays pressed from the start to the end, instead of a click at each place.
        is_dragged: bool,
    },
}

impl Lesson {
    /// Where the cube looks up.
    pub const TOP: [[f32; 3]; 2] = [[-0.5, 0.5, -0.5], [0.5; 3]];
    /// The whole cube.
    pub const ALL: [[f32; 3]; 2] = [[-0.5; 3], [0.5; 3]];
    /// What most examples have: the whole cube is selected, and the mouse does not move yet.
    pub const PLAIN: Self = Self {
        selects: Domain::Face,
        pieces: 1,
        is_open: false,
        chosen: Self::ALL,
        cursor: None,
        room: 0.3,
        grab: Grab::Free,
        pull: [0.0; 2],
        purpose: "",
        keys: &[],
    };
    /// Holds what the mouse does to an axis.
    pub const AXES: KeyHelp = KeyHelp {
        keys: &[
            KeyPart::Key(Key::X),
            KeyPart::Key(Key::Y),
            KeyPart::Key(Key::Z),
        ],
        effect: "Locks to an axis",
    };
    pub const SLOW: KeyHelp = KeyHelp {
        keys: &[KeyPart::Shift],
        effect: "Goes slowly",
    };
    pub const LENGTH: KeyHelp = Self::number("Exact length");
    pub const ANGLE: KeyHelp = Self::number("Exact angle");
    pub const CANCEL: KeyHelp = KeyHelp {
        keys: &[KeyPart::Key(Key::Escape), KeyPart::RightButton],
        effect: "Cancels",
    };

    /// The row for a number that the user types.
    ///
    /// # Arguments
    ///
    /// * `effect` - What the number is, in English.
    pub const fn number(effect: &'static str) -> KeyHelp {
        KeyHelp {
            keys: &[KeyPart::Digits],
            effect,
        }
    }

    /// The row for the wheel of the mouse.
    ///
    /// # Arguments
    ///
    /// * `effect` - What it changes, in English.
    pub const fn wheel(effect: &'static str) -> KeyHelp {
        KeyHelp {
            keys: &[KeyPart::Wheel],
            effect,
        }
    }

    /// A place where the cube is not.
    pub const NOTHING: [[f32; 3]; 2] = [[1.0; 3]; 2];

    /// The cube of the example, with what is selected. Its sides are a meter long.
    ///
    /// # Panics
    ///
    /// If its sides have no piece.
    pub fn cube(&self) -> EditMesh {
        const CLOSE: f32 = 1e-4;
        let (positions, faces) = cube(self.pieces, self.is_open);
        let mesh = EditMesh::new(positions, &faces, &[]);
        let mut mesh = mesh.expect("a cube is a valid mesh");
        let [least, most] = self.chosen.map(Vec3::from);
        let (least, most) = (least - CLOSE, most + CLOSE);
        let is_in = |vertex: u32| {
            let place = mesh.position(vertex);
            place.cmpge(least).all() && place.cmple(most).all()
        };
        let is_chosen = |element: u32| match self.selects {
            Domain::Vertex => is_in(element),
            Domain::Edge => mesh.edges()[element as usize].into_iter().all(is_in),
            _ => faces[element as usize].iter().copied().all(is_in),
        };
        let selection = Selection::of_elements(&mesh, self.selects, is_chosen);
        selection.write(&mut mesh);
        mesh
    }
}

/// The vertices and the faces of a cube.
///
/// # Arguments
///
/// * `pieces` - How many pieces each side is cut into.
/// * `is_open` - Whether the top is missing.
fn cube(pieces: u32, is_open: bool) -> (Vec<Vec3>, Vec<Vec<u32>>) {
    let mut positions = Vec::new();
    let mut known = HashMap::new();
    let mut vertex = |place: [u32; 3]| {
        *known.entry(place).or_insert_with(|| {
            let place = place.map(|part| part as f32 / pieces as f32 - 0.5);
            positions.push(Vec3::from(place));
            positions.len() as u32 - 1
        })
    };
    let squares = (0..pieces).flat_map(|row| (0..pieces).map(move |column| (row, column)));
    let sides = (0..3).flat_map(|axis| [(axis, 0), (axis, pieces)]);
    let sides = sides.filter(|side| !is_open || *side != (1, pieces));
    let faces = sides.flat_map(|side| squares.clone().map(move |square| (side, square)));
    let faces = faces.map(|((axis, far), (row, column))| {
        let mut face = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(across, up)| {
            let mut place = [far; 3];
            place[(axis + 1) % 3] = row + across;
            place[(axis + 2) % 3] = column + up;
            vertex(place)
        });
        if far == 0 {
            face.reverse();
        }
        face.to_vec()
    });
    let faces = faces.collect();
    (positions, faces)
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
            Self::Edge(_) | Self::Line { .. } => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_of_the_cube_looks_up() {
        let lesson = Lesson {
            chosen: Lesson::TOP,
            ..Lesson::PLAIN
        };
        let mesh = lesson.cube();
        let selection = Selection::of(&mesh);
        assert_eq!(selection.elements(Domain::Face).count(), 1);
        assert_eq!(selection.normal(&mesh), Vec3::Y);
        assert_eq!(selection.center(&mesh), Vec3::Y * 0.5);
    }

    #[test]
    fn the_cube_is_cut_into_pieces() {
        let (positions, faces) = cube(3, false);
        assert_eq!((positions.len(), faces.len()), (56, 54));
        let mesh = EditMesh::new(positions, &faces, &[]).unwrap();
        assert_eq!(mesh.count(Domain::Edge), 108);
        for face in 0..54 {
            let middle = faces[face as usize].iter().map(|it| mesh.position(*it));
            let middle = middle.sum::<Vec3>() / 4.0;
            assert!(mesh.face_normal(face).dot(middle) > 0.49);
        }
    }
}
