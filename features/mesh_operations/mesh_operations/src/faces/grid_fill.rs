use crate::common::{is_hidden, selected, with_selection};
use crate::fill::{is_face, rings, turned_like_neighbors};
use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, LARGEST, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{Selection, angle_between};
use modeling_types::{Operation, OperationError};

/// Fills a closed line of selected edges with a grid of faces with four sides. It needs an even
/// number of edges.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.grid_fill")]
pub struct GridFill {
    /// How many faces there are along the first side of the grid. 0 makes the grid as square as it
    /// can be.
    pub columns: u32,
    /// Turns the corners of the grid by this many vertices. At 0, they are where the line turns the
    /// most.
    pub turn: i32,
}

impl Operation for GridFill {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let rings = rings(mesh, &topology, &selection);
        let [ring] = &rings[..] else {
            return Err(OperationError::new("select one closed line of edges"));
        };
        if ring.len() % 2 != 0 || ring.len() < 4 {
            return Err(OperationError::new(
                "the line needs an even number of edges",
            ));
        }
        if is_full(&topology, &selection, mesh, ring) {
            return Err(OperationError::new("this line is filled already"));
        }
        let half = ring.len() / 2;
        let columns = match self.columns as usize {
            0 => half / 2,
            columns => columns.min(half - 1),
        };
        if columns * (half - columns) > LARGEST {
            return Err(OperationError::too_large());
        }
        let ring = turned_like_neighbors(mesh, &topology, ring.clone());
        let grid = Grid {
            mesh,
            topology: &topology,
            ring: self.starting_at_corner(mesh, ring, columns),
            columns,
            rows: half - columns,
        };
        let mut builder = MeshBuilder::new(mesh);
        builder.copy_all(|position| position);
        let first = builder.face_count() as u32;
        grid.fill(&mut builder);
        let mesh = builder.finish();
        let selection = Selection::of_faces(&mesh, |face| face >= first);
        Ok(with_selection(mesh, &selection))
    }
}

impl GridFill {
    /// The line, from the first corner of the grid.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `ring` - The vertices of the line.
    /// * `columns` - How many faces there are along the first side.
    fn starting_at_corner(&self, mesh: &EditMesh, mut ring: Vec<u32>, columns: usize) -> Vec<u32> {
        let count = ring.len();
        let place = |index: usize| mesh.position(ring[index % count]);
        let bends = (0..count).map(|index| {
            let before = place(index) - place(index + count - 1);
            angle_between(before, place(index + 1) - place(index))
        });
        let bends: Vec<_> = bends.collect();
        let corners = [0, columns, count / 2, count / 2 + columns];
        let bend = |start: usize| -> f32 {
            corners
                .iter()
                .map(|corner| bends[(start + corner) % count])
                .sum()
        };
        let best = (0..count)
            .rev()
            .max_by(|a, b| bend(*a).total_cmp(&bend(*b)));
        let turn = self.turn.rem_euclid(count as i32) as usize;
        ring.rotate_left((best.unwrap_or(0) + turn) % count);
        ring
    }
}

/// Whether the selected faces go all along a closed line, or one face does.
///
/// # Arguments
///
/// * `topology` - The topology of the mesh.
/// * `selection` - What is selected.
/// * `mesh` - The mesh.
/// * `ring` - The vertices of the line.
fn is_full(topology: &Topology, selection: &Selection, mesh: &EditMesh, ring: &[u32]) -> bool {
    let nexts = ring.iter().cycle().skip(1);
    let mut sides = ring.iter().zip(nexts);
    let is_covered = sides.all(|(a, b)| {
        let mut corners = topology.vertex_corners(*a).iter();
        corners.any(|corner| {
            let ends = [topology.next(*corner), topology.previous(*corner)];
            let goes_along = ends.iter().any(|end| mesh.corner_vertex(*end) == *b);
            goes_along && selection.faces[topology.corner_face(*corner) as usize]
        })
    });
    is_covered || is_face(mesh, topology, ring)
}

/// A grid between four sides.
struct Grid<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    /// The vertices around it, from a corner.
    ring: Vec<u32>,
    columns: usize,
    rows: usize,
}

impl Grid<'_> {
    /// Adds the vertices inside of the grid, and the faces.
    ///
    /// # Arguments
    ///
    /// * `builder` - Where to add them. It has all the vertices of the mesh.
    fn fill(&self, builder: &mut MeshBuilder) {
        let mut points = Vec::new();
        for row in 0..=self.rows {
            for column in 0..=self.columns {
                points.push(self.point(builder, column, row));
            }
        }
        let at = |column: usize, row: usize| points[row * (self.columns + 1) + column].clone();
        let beside = self
            .ring
            .iter()
            .flat_map(|it| self.topology.vertex_faces(*it));
        let beside = beside.filter(|face| !is_hidden(self.mesh, *face));
        let from = beside.min().map_or(Mix::nothing(), Mix::copy);
        for row in 0..self.rows {
            for column in 0..self.columns {
                let corners = [
                    at(column, row),
                    at(column + 1, row),
                    at(column + 1, row + 1),
                    at(column, row + 1),
                ];
                builder.face(corners, from.clone());
            }
        }
    }

    /// The vertex of a point of the grid, with the corners that it is made from. The ones inside
    /// are added.
    ///
    /// # Arguments
    ///
    /// * `builder` - Where to add it.
    /// * `column` - How far it is along the first side.
    /// * `row` - How far it is from this side.
    fn point(&self, builder: &mut MeshBuilder, column: usize, row: usize) -> (u32, Mix) {
        let (columns, rows) = (self.columns, self.rows);
        let count = self.ring.len();
        let on_border = match (column, row) {
            (_, 0) => Some(column),
            (_, row) if column == columns => Some(columns + row),
            (_, row) if row == rows => Some(2 * columns + rows - column),
            (0, _) => Some(count - row),
            _ => None,
        };
        let corner = |vertex: u32| self.topology.vertex_corners(vertex).first().copied();
        if let Some(index) = on_border {
            let vertex = self.ring[index % count];
            return (vertex, corner(vertex).map_or(Mix::nothing(), Mix::copy));
        }
        let [along, across] = [column as f32 / columns as f32, row as f32 / rows as f32];
        let sides = [
            (self.ring[column], 1.0 - across),
            (self.ring[columns + row], along),
            (self.ring[2 * columns + rows - column], across),
            (self.ring[count - row], 1.0 - along),
        ];
        let corners = [
            (self.ring[0], (1.0 - along) * (1.0 - across)),
            (self.ring[columns], along * (1.0 - across)),
            (self.ring[columns + rows], along * across),
            (self.ring[2 * columns + rows], (1.0 - along) * across),
        ];
        let sum = |points: [(u32, f32); 4]| {
            let points = points.map(|(vertex, part)| self.mesh.position(vertex) * part);
            points.into_iter().sum::<Vec3>()
        };
        let vertex = builder.vertex(sum(sides) - sum(corners), Mix::weighted(sides));
        let from = sides
            .iter()
            .filter_map(|(vertex, part)| Some((corner(*vertex)?, *part)));
        (vertex, Mix::weighted(from))
    }
}
