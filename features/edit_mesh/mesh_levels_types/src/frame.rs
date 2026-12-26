use crate::squares::Squares;
use edit_mesh_types::{Domain, EditMesh, Relief, Topology};
use glam::{Mat3, Vec3};
use mesh_tools_types::in_parallel;

/// The directions that the offsets of a level are along, see [`Relief::offsets`]. They come from the shape without this
/// level, so the details move and turn with it.
pub struct Frames<'a> {
    squares: &'a Squares,
    positions: &'a [Vec3],
    /// Where the surface looks at each vertex.
    normals: Vec<Vec3>,
}

impl<'a> Frames<'a> {
    /// Those of a level.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh of the level.
    /// * `topology` - What is around each of its elements.
    /// * `squares` - Where its vertices are in the details.
    /// * `positions` - Where its vertices are without this level.
    pub fn new(
        mesh: &EditMesh,
        topology: &Topology,
        squares: &'a Squares,
        positions: &'a [Vec3],
    ) -> Self {
        let faces = in_parallel(mesh.count(Domain::Face), |face| {
            let mut corners = mesh.face(face as u32).vertices();
            let mut next = || {
                corners
                    .next()
                    .map_or(Vec3::ZERO, |it| positions[it as usize])
            };
            let [a, b, c, d] = [next(), next(), next(), next()];
            (c - a).cross(d - b)
        });
        let normals = in_parallel(positions.len(), |vertex| {
            let around = topology.vertex_faces(vertex as u32);
            let sum: Vec3 = around.map(|face| faces[face as usize]).sum();
            sum.normalize_or(Vec3::Z)
        });
        Self {
            squares,
            positions,
            normals,
        }
    }

    /// The directions at a point: along the middle of the two sides of its square, across that, and out of the surface.
    ///
    /// # Arguments
    ///
    /// * `point` - The point, as a place in [`Squares::points`].
    pub fn at(&self, point: usize) -> Mat3 {
        /// The sum of two opposite sides is only what rounding leaves, and says nothing about a direction.
        const CLEAR: f32 = 1e-3;
        let side = Relief::side(self.squares.level());
        let inside = point % (side * side);
        let place = |point: usize| self.positions[self.squares.points()[point] as usize];
        let along = |step: usize, is_last: bool| {
            let way = match is_last {
                true => place(point) - place(point - step),
                false => place(point + step) - place(point),
            };
            way.normalize_or_zero()
        };
        let [column, row] = [inside % side, inside / side];
        let sides = [along(1, column + 1 == side), along(side, row + 1 == side)];
        let normal = self.normals[self.squares.points()[point] as usize];
        let flat = [sides[0] + sides[1], sides[0]].map(|it| it.reject_from_normalized(normal));
        let is_clear = |way: &Vec3| way.length() > CLEAR;
        let known = flat.into_iter().find(is_clear).map(Vec3::normalize);
        let along = known.unwrap_or_else(|| normal.any_orthonormal_vector());
        Mat3::from_cols(along, normal.cross(along), normal)
    }
}
