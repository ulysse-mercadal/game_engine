use crate::{SculptEdit, SculptInput, new_group};
use edit_mesh_types::{Domain, EditMesh, names};
use glam::Vec3;
use mesh_tools_types::in_parallel;

/// Says how far each vertex is from where a spread starts. It is infinite for one that nothing leads to.
pub type SpreadWays = fn(&SpreadInput) -> Vec<f32>;

/// What a spread makes of what it reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpreadMade {
    Mask,
    NewGroup,
    /// The group of the face where it starts.
    SameGroup,
}

/// Where a spread starts.
pub struct SpreadInput<'a> {
    pub sculpture: &'a SculptInput<'a>,
    /// The face that the user points at, then the same one on the other sides of the symmetry.
    pub starts: &'a [u32],
}

/// What a spread does and to what, however far it goes.
#[derive(Clone, Copy, Debug)]
pub struct SpreadLook {
    pub made: SpreadMade,
    /// Whether it changes what it does not reach.
    pub is_inverted: bool,
    /// Whether what is already protected stays so.
    pub keeps_mask: bool,
}

/// Something that grows from a place of the surface.
pub struct Spread {
    look: SpreadLook,
    ways: Vec<f32>,
    /// Before it.
    mask: Vec<f32>,
    groups: Vec<i32>,
    /// Whether each vertex, then each face, is put away and stays as it is.
    hidden: [Vec<bool>; 2],
    /// Where the faces go.
    group: i32,
}

impl Spread {
    /// A spread that starts from a face.
    ///
    /// # Arguments
    ///
    /// * `input` - The sculpture.
    /// * `start` - The face.
    /// * `mirror` - The axes of the mesh that the spread is the same on both sides of.
    /// * `ways` - Says how far the vertices are.
    /// * `look` - What it does.
    pub fn new(
        input: &SculptInput,
        start: u32,
        mirror: [bool; 3],
        ways: SpreadWays,
        look: SpreadLook,
    ) -> Self {
        let mesh = input.mesh;
        let hidden = mesh.values::<bool>(Domain::Vertex, names::HIDDEN);
        let hidden = hidden.map_or_else(|| vec![false; input.mask.len()], <[bool]>::to_vec);
        Self {
            look,
            ways: ways(&SpreadInput {
                sculpture: input,
                starts: &on_all_sides(input, start, mirror),
            }),
            mask: input.mask.to_vec(),
            groups: input.groups.to_vec(),
            hidden: [hidden, input.hidden.to_vec()],
            group: match look.made {
                SpreadMade::SameGroup => input.groups[start as usize],
                SpreadMade::Mask | SpreadMade::NewGroup => new_group(input.groups),
            },
        }
    }

    /// How far it has to go to take a whole face.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh that it was made for.
    /// * `face` - The face.
    pub fn reach_of(&self, mesh: &EditMesh, face: u32) -> f32 {
        let vertices = mesh.face(face).vertices();
        let ways = vertices.map(|vertex| self.ways[vertex as usize]);
        ways.fold(0.0, f32::max)
    }

    /// What the sculpture becomes.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh that it was made for.
    /// * `reach` - How far it goes.
    pub fn edit(&self, mesh: &EditMesh, reach: f32) -> SculptEdit {
        let is_taken = |way: f32| (way <= reach) != self.look.is_inverted;
        let [hidden_vertices, hidden_faces] = &self.hidden;
        if self.look.made != SpreadMade::Mask {
            return SculptEdit::Groups(in_parallel(self.groups.len(), |face| {
                let is_kept = hidden_faces[face] || !is_taken(self.reach_of(mesh, face as u32));
                if is_kept {
                    self.groups[face]
                } else {
                    self.group
                }
            }));
        }
        SculptEdit::Mask(in_parallel(self.mask.len(), |vertex| {
            let new = f32::from(u8::from(is_taken(self.ways[vertex])));
            match (hidden_vertices[vertex], self.look.keeps_mask) {
                (true, _) => self.mask[vertex],
                (false, true) => new.max(self.mask[vertex]),
                (false, false) => new,
            }
        }))
    }
}

/// A face, then the visible one that is there on each other side of a symmetry, if there is one.
///
/// # Arguments
///
/// * `input` - The sculpture.
/// * `face` - The face.
/// * `mirror` - The axes of the symmetry.
fn on_all_sides(input: &SculptInput, face: u32, mirror: [bool; 3]) -> Vec<u32> {
    let center = input.center(face);
    let corners = input.mesh.face(face).vertices();
    let sizes = corners.map(|vertex| input.mesh.position(vertex).distance(center));
    let size = sizes.fold(0.0, f32::max) * 2.0;
    let signs = mirror.map(|is_on| if is_on { &[1.0, -1.0][..] } else { &[1.0] });
    let mut all = vec![face];
    for x in signs[0] {
        for y in signs[1] {
            let places = signs[2].iter().map(|z| center * Vec3::new(*x, *y, *z));
            let others = places.filter(|place| *place != center);
            all.extend(others.filter_map(|place| closest(input, place, size)));
        }
    }
    all.sort_unstable_by_key(|other| (*other != face, *other));
    all.dedup();
    all
}

/// The visible face whose middle is the closest to a place. `None` if there is none that is near enough.
///
/// # Arguments
///
/// * `input` - The sculpture.
/// * `place` - The place.
/// * `farthest` - How far to look for it.
fn closest(input: &SculptInput, place: Vec3, farthest: f32) -> Option<u32> {
    let far = in_parallel(input.groups.len(), |face| match input.hidden[face] {
        true => f32::INFINITY,
        false => input.center(face as u32).distance(place),
    });
    let near = (0..).zip(far).filter(|(_, far)| *far <= farthest);
    let closest = near.min_by(|a, b| a.1.total_cmp(&b.1));
    closest.map(|(face, _)| face)
}
