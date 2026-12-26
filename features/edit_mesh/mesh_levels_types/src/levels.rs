use crate::frame::Frames;
use crate::painted;
use crate::smooth::{Rules, Sharpness, subdivide};
use crate::squares::Squares;
use edit_mesh_types::{Domain, EditMesh, Relief, Topology};
use glam::Vec3;
use mesh_tools_types::in_parallel;

/// The faces of a mesh once they are cut several times. It takes a while to prepare, but then follows fast where the vertices
/// of the mesh go and what its [`Relief`] becomes.
pub struct Levels {
    base: EditMesh,
    topology: Topology,
    sharp: Sharpness,
    levels: Vec<Level>,
}

/// How many faces a mesh has once they are cut several times.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `count` - How many times.
pub fn face_count(mesh: &EditMesh, count: u32) -> usize {
    let Some(more) = count.checked_sub(1) else {
        return mesh.count(Domain::Face);
    };
    let faces = mesh.count(Domain::Corner);
    faces.saturating_mul(4_usize.saturating_pow(more))
}

/// The mesh at one of the levels.
struct Level {
    /// Without any detail.
    mesh: EditMesh,
    topology: Topology,
    sharp: Sharpness,
    squares: Squares,
}

impl Levels {
    /// Cuts the faces of a mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `count` - How many times.
    pub fn new(mesh: &EditMesh, count: u32) -> Self {
        let base = mesh.without_relief();
        let mut levels = Self {
            topology: Topology::new(&base),
            sharp: Sharpness::new(&base),
            base,
            levels: Vec::new(),
        };
        (0..count).for_each(|_| levels.add());
        levels
    }

    /// Cuts all the faces once more.
    fn add(&mut self) {
        let (mesh, topology, sharp) = self.below(self.count() + 1);
        let (fine, sharp) = subdivide(mesh, topology, sharp, false);
        let squares = match self.levels.last() {
            Some(last) => last.squares.next(&last.mesh, &fine),
            None => Squares::first(&fine),
        };
        self.levels.push(Level {
            topology: Topology::new(&fine),
            mesh: fine,
            sharp,
            squares,
        });
    }

    /// How many times the faces are cut.
    pub fn count(&self) -> u32 {
        self.levels.len() as u32
    }

    /// Whether they are the ones of a mesh, wherever its vertices are and whatever its details.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn are_of(&self, mesh: &EditMesh) -> bool {
        self.base.is_moved_copy(mesh, &[])
    }

    /// Whether a mesh has the faces of a level.
    ///
    /// # Arguments
    ///
    /// * `level` - The level, from 1.
    /// * `mesh` - The mesh.
    pub fn have_faces_of(&self, level: u32, mesh: &EditMesh) -> bool {
        self.levels[level as usize - 1].mesh.has_same_faces(mesh)
    }

    /// The mesh that is cut to make a level.
    ///
    /// # Arguments
    ///
    /// * `level` - The level, from 1.
    fn below(&self, level: u32) -> (&EditMesh, &Topology, &Sharpness) {
        match level.checked_sub(2) {
            Some(below) => {
                let below = &self.levels[below as usize];
                (&below.mesh, &below.topology, &below.sharp)
            }
            None => (&self.base, &self.topology, &self.sharp),
        }
    }

    /// Which vertices are in the square of each corner.
    ///
    /// # Arguments
    ///
    /// * `level` - The level, from 1.
    pub(crate) fn squares(&self, level: u32) -> &Squares {
        &self.levels[level as usize - 1].squares
    }

    /// Where a level puts its vertices, from where those of the one before are.
    ///
    /// # Arguments
    ///
    /// * `level` - The level, from 1.
    /// * `positions` - Where the vertices of the one before are.
    /// * `is_simple` - Whether the shape stays the same, instead of getting round.
    pub(crate) fn cut(&self, level: u32, positions: &[Vec3], is_simple: bool) -> Vec<Vec3> {
        let (mesh, topology, sharp) = self.below(level);
        Rules::new(mesh, topology, sharp, positions).places(is_simple)
    }

    /// The directions of the offsets of a level.
    ///
    /// # Arguments
    ///
    /// * `level` - The level, from 1.
    /// * `positions` - Where its vertices are without it.
    fn frames<'a>(&'a self, level: u32, positions: &'a [Vec3]) -> Frames<'a> {
        let level = &self.levels[level as usize - 1];
        Frames::new(&level.mesh, &level.topology, &level.squares, positions)
    }

    /// Where the vertices of a level are, with the details of a mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - A mesh that they [are of](Self::are_of).
    /// * `level` - The level. 0 for the mesh itself.
    pub(crate) fn positions(&self, mesh: &EditMesh, level: u32) -> Vec<Vec3> {
        let first = mesh.positions().to_vec();
        (1..=level).fold(first, |below, level| {
            let flat = self.cut(level, &below, false);
            let relief = mesh.relief().filter(|it| it.level_count() >= level);
            let offsets = relief.map(|relief| relief.offsets(level));
            let is_flat = |offsets: &&[Vec3]| offsets.iter().all(|it| *it == Vec3::ZERO);
            match offsets.filter(|offsets| !is_flat(offsets)) {
                Some(offsets) => self.moved(level, &flat, offsets),
                None => flat,
            }
        })
    }

    /// Adds the details of a level. Where several squares meet, they all count as much.
    ///
    /// # Arguments
    ///
    /// * `level` - The level, from 1.
    /// * `positions` - Where its vertices are without it.
    /// * `offsets` - Its details.
    fn moved(&self, level: u32, positions: &[Vec3], offsets: &[Vec3]) -> Vec<Vec3> {
        let frames = self.frames(level, positions);
        let squares = self.squares(level);
        in_parallel(positions.len(), |vertex| {
            let points = squares.points_of(vertex);
            let moves = points.iter().map(|point| {
                let point = *point as usize;
                frames.at(point) * offsets[point]
            });
            positions[vertex] + moves.sum::<Vec3>() / points.len().max(1) as f32
        })
    }

    /// The details that put the vertices of a level somewhere.
    ///
    /// # Arguments
    ///
    /// * `level` - The level, from 1.
    /// * `flat` - Where they are without it.
    /// * `positions` - Where they go.
    fn measured(&self, level: u32, flat: &[Vec3], positions: &[Vec3]) -> Vec<Vec3> {
        let frames = self.frames(level, flat);
        let points = self.squares(level).points();
        in_parallel(points.len(), |point| {
            let vertex = points[point] as usize;
            let offset = positions[vertex] - flat[vertex];
            match offset == Vec3::ZERO {
                true => offset,
                false => frames.at(point).transpose() * offset,
            }
        })
    }

    /// The mesh at a level, with its details and with what is painted on them.
    ///
    /// # Arguments
    ///
    /// * `mesh` - A mesh that they [are of](Self::are_of).
    /// * `level` - The level, up to [`count`](Self::count). 0 for the mesh itself, see [`base_of`](crate::base_of).
    pub fn raised(&self, mesh: &EditMesh, level: u32) -> EditMesh {
        let Some(index) = level.checked_sub(1) else {
            return painted::base_of(mesh);
        };
        let here = &self.levels[index as usize];
        let mut raised = here.mesh.clone();
        let positions = self.positions(mesh, level);
        raised.positions_mut().copy_from_slice(&positions);
        if let Some(relief) = mesh.relief() {
            painted::show(&mut raised, &here.topology, relief, &here.squares);
        }
        raised
    }

    /// The mesh whose details give what the user made of a level. Its own vertices do not move, and the finer levels follow
    /// what is below them.
    ///
    /// # Arguments
    ///
    /// * `mesh` - A mesh that they [are of](Self::are_of), as it was before.
    /// * `level` - The level, from 1.
    /// * `sculpted` - What [`raised`](Self::raised) gave for this level, once it is changed. It still has the same faces.
    pub fn sculpted(&self, mesh: &EditMesh, level: u32, sculpted: &EditMesh) -> EditMesh {
        let mut changed = self.reshaped(mesh, level, sculpted.positions());
        let here = &self.levels[level as usize - 1];
        painted::keep(&mut changed, &here.mesh, sculpted, &here.squares);
        changed
    }

    /// The same mesh, with the details that put the vertices of a level somewhere. Those of the levels below go to the same
    /// places.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `level` - The level, from 1.
    /// * `positions` - Where its vertices go.
    pub(crate) fn reshaped(&self, mesh: &EditMesh, level: u32, positions: &[Vec3]) -> EditMesh {
        let corners = mesh.count(Domain::Corner);
        let relief = mesh.relief().cloned();
        let mut relief = relief.unwrap_or_else(|| Relief::flat(corners, level));
        for level in 1..=level {
            let below = match level {
                1 => mesh.positions(),
                _ => &positions[..self.below(level).0.count(Domain::Vertex)],
            };
            let flat = self.cut(level, below, false);
            relief.set_offsets(level, self.measured(level, &flat, positions));
        }
        let mut changed = mesh.clone();
        let fits = changed.set_relief(Some(relief));
        fits.expect("the faces are the same");
        changed
    }

    /// The same shape with another level, that starts flat between the points of the last one or is round.
    ///
    /// # Arguments
    ///
    /// * `mesh` - A mesh that they [are of](Self::are_of), with one level less than they have.
    /// * `is_simple` - Whether the new level is flat.
    pub fn deeper(&self, mesh: &EditMesh, is_simple: bool) -> EditMesh {
        let level = self.count();
        let deeper = painted::with_level_count(mesh, level);
        if !is_simple {
            return deeper;
        }
        let below = self.positions(mesh, level - 1);
        let mut relief = deeper.relief().cloned().unwrap_or_default();
        let [flat, round] = [true, false].map(|is_simple| self.cut(level, &below, is_simple));
        relief.set_offsets(level, self.measured(level, &round, &flat));
        let mut deeper = deeper;
        let fits = deeper.set_relief(Some(relief));
        fits.expect("the faces are the same");
        deeper
    }

    /// The same shape, whose own vertices are where the last level puts them.
    ///
    /// # Arguments
    ///
    /// * `mesh` - A mesh that they [are of](Self::are_of), with as many levels as they have.
    pub fn with_new_base(&self, mesh: &EditMesh) -> EditMesh {
        let positions = self.positions(mesh, self.count());
        let mut changed = mesh.clone();
        let own = mesh.count(Domain::Vertex);
        changed.positions_mut().copy_from_slice(&positions[..own]);
        self.reshaped(&changed, self.count(), &positions)
    }
}
