use crate::squares::Squares;
use edit_mesh_types::{AttributeValue, Domain, EditMesh, FaceCorners, Relief, Topology, names};
use glam::Vec4;
use mesh_tools_types::hide_faces;
use std::ops::{Add, Mul, Sub};

/// A number, or several, that can be between two others.
trait Smooth:
    AttributeValue + PartialEq + Add<Output = Self> + Sub<Output = Self> + Mul<f32, Output = Self>
{
    /// The closest value that something painted can have.
    fn bounded(self) -> Self;
}

impl Smooth for f32 {
    fn bounded(self) -> Self {
        self.clamp(0.0, 1.0)
    }
}

/// A color that is multiplied by how much it covers, which is then the most that it has of each light.
impl Smooth for Vec4 {
    fn bounded(self) -> Self {
        let cover = self.w.clamp(0.0, 1.0);
        self.clamp(Self::ZERO, Self::splat(cover))
    }
}

/// Puts what is painted on details on the mesh of a level. A mesh without anything painted keeps what its faces have.
///
/// # Arguments
///
/// * `mesh` - The mesh of the level.
/// * `topology` - What is around each of its elements.
/// * `relief` - The details.
/// * `squares` - Where the vertices and the faces are in the details.
pub fn show(mesh: &mut EditMesh, topology: &Topology, relief: &Relief, squares: &Squares) {
    show_points::<f32>(mesh, relief, squares, names::MASK);
    show_points::<Vec4>(mesh, relief, squares, names::COLOR);
    if let Some(groups) = of_faces::<i32>(relief, squares, names::GROUP) {
        store(mesh, Domain::Face, names::GROUP, groups);
    }
    if let Some(hidden) = of_faces::<bool>(relief, squares, names::HIDDEN) {
        hide_faces(mesh, topology, &hidden);
    }
}

/// Keeps what the user painted on the mesh of a level.
///
/// # Arguments
///
/// * `mesh` - What has the details. It still has what was painted before.
/// * `plain` - The mesh of the level, without what is painted on the details.
/// * `sculpted` - The same, once the user painted it.
/// * `squares` - Where the vertices and the faces are in the details.
pub fn keep(mesh: &mut EditMesh, plain: &EditMesh, sculpted: &EditMesh, squares: &Squares) {
    let Some(mut relief) = mesh.relief().cloned() else {
        return;
    };
    let by_vertex = [plain, sculpted].map(by_vertex);
    let plain = by_vertex[0].as_ref().unwrap_or(plain);
    let sculpted = by_vertex[1].as_ref().unwrap_or(sculpted);
    let kept = [
        keep_points::<f32>(&mut relief, [plain, sculpted], squares, names::MASK),
        keep_points::<Vec4>(&mut relief, [plain, sculpted], squares, names::COLOR),
        keep_faces::<i32>(&mut relief, [plain, sculpted], squares, names::GROUP),
        keep_faces::<bool>(&mut relief, [plain, sculpted], squares, names::HIDDEN),
    ];
    let names = [names::MASK, names::COLOR, names::GROUP, names::HIDDEN];
    for (name, _) in names.iter().zip(kept).filter(|(_, is_kept)| !is_kept) {
        let domains = [Domain::Vertex, Domain::Edge, Domain::Face, Domain::Corner];
        for domain in domains {
            mesh.remove_values(domain, name);
        }
    }
    let fits = mesh.set_relief(Some(relief));
    fits.expect("the faces are the same");
}

/// The same mesh with a single color at each vertex. `None` if it is so already.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn by_vertex(mesh: &EditMesh) -> Option<EditMesh> {
    let colors = mesh.values::<Vec4>(Domain::Corner, names::COLOR)?;
    let means = means(mesh, |corner| colors[corner as usize]);
    let mut changed = mesh.clone();
    changed.remove_values(Domain::Corner, names::COLOR);
    store(&mut changed, Domain::Vertex, names::COLOR, means);
    Some(changed)
}

/// Gives values to a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - What has the values.
/// * `name` - The name of the values.
/// * `values` - One for each element.
fn store<T: AttributeValue>(mesh: &mut EditMesh, domain: Domain, name: &str, values: Vec<T>) {
    let stored = mesh.set_values(domain, name, values);
    stored.expect("each one has a value");
}

/// How many steps of the last level there are in one of a level. `None` if there is nothing finer.
///
/// # Arguments
///
/// * `relief` - The details.
/// * `level` - The level.
fn steps(relief: &Relief, level: u32) -> Option<usize> {
    let finer = relief.level_count().checked_sub(level)?;
    Some(1 << finer)
}

/// Where a point or a cell of a square is, a number of times finer.
///
/// # Arguments
///
/// * `index` - The place in all the squares.
/// * `sides` - How many there are along a side now, then in the finer squares.
/// * `steps` - How many fine ones there are in one.
fn finer(index: usize, sides: [usize; 2], steps: usize) -> usize {
    let [side, fine_side] = sides;
    let (square, inside) = (index / side.pow(2), index % side.pow(2));
    let (row, column) = (inside / side, inside % side);
    square * fine_side.pow(2) + row * steps * fine_side + column * steps
}

/// Puts numbers of the details on the vertices of a mesh, if there are some.
///
/// # Arguments
///
/// * `mesh` - The mesh of a level.
/// * `relief` - The details.
/// * `squares` - Where its vertices are in the details.
/// * `name` - The name of the numbers.
fn show_points<T: Smooth>(mesh: &mut EditMesh, relief: &Relief, squares: &Squares, name: &str) {
    let painted = relief.painted::<T>(Domain::Vertex, name);
    let Some((painted, steps)) = painted.zip(steps(relief, squares.level())) else {
        return;
    };
    let sides = [squares.level(), relief.level_count()].map(Relief::side);
    let values = (0..mesh.count(Domain::Vertex)).map(|vertex| {
        let points = squares.points_of(vertex);
        let values = points
            .iter()
            .map(|point| painted[finer(*point as usize, sides, steps)]);
        let sum = values.fold(T::default(), |sum, value| sum + value);
        sum * (1.0 / points.len().max(1) as f32)
    });
    let values = values.collect();
    mesh.remove_values(Domain::Corner, name);
    store(mesh, Domain::Vertex, name, values);
}

/// What the faces of a level have in the details, or `None` if there is nothing.
///
/// # Arguments
///
/// * `relief` - The details.
/// * `squares` - Where the faces are in the details.
/// * `name` - The name of the values.
fn of_faces<T: AttributeValue>(relief: &Relief, squares: &Squares, name: &str) -> Option<Vec<T>> {
    let painted = relief.painted::<T>(Domain::Face, name)?;
    let steps = steps(relief, squares.level())?;
    let sides = [squares.level(), relief.level_count()].map(|level| Relief::side(level) - 1);
    let mut values = vec![T::default(); squares.faces().len()];
    for (cell, face) in squares.faces().enumerate() {
        values[face as usize] = painted[finer(cell, sides, steps)];
    }
    Some(values)
}

/// Keeps the numbers of the vertices of a level. The points between them follow what changed. Returns whether there are
/// some.
///
/// # Arguments
///
/// * `relief` - The details.
/// * `meshes` - The mesh of the level without what is painted on the details, then with it.
/// * `squares` - Where its vertices are in the details.
/// * `name` - The name of the numbers.
fn keep_points<T: Smooth>(
    relief: &mut Relief,
    meshes: [&EditMesh; 2],
    squares: &Squares,
    name: &str,
) -> bool {
    let [plain, new] = meshes.map(|mesh| mesh.values::<T>(Domain::Vertex, name));
    let Some(new) = new else {
        relief.paint::<T>(Domain::Vertex, name, None);
        return false;
    };
    let at = |values: &[T]| -> Vec<T> {
        let points = squares.points().iter();
        points.map(|vertex| values[*vertex as usize]).collect()
    };
    let level = squares.level();
    let new = at(new);
    let count = relief.level_count();
    let painted = match relief.painted::<T>(Domain::Vertex, name) {
        None if plain.is_some_and(|plain| at(plain) == new) => return true,
        None => stretched(&new, level, count),
        Some(old) => {
            let change = shrunk(old, count, level);
            let change = new.iter().zip(change).map(|(new, old)| *new - old);
            let change: Vec<_> = change.collect();
            if change.iter().all(|it| *it == T::default()) {
                return true;
            }
            let change = stretched(&change, level, count);
            changed(old, change)
        }
    };
    relief.paint(Domain::Vertex, name, Some(painted));
    true
}

/// Some numbers once they changed. What was already close to a limit stops there.
///
/// # Arguments
///
/// * `old` - The numbers.
/// * `change` - What is added to each of them.
fn changed<T: Smooth>(old: &[T], change: Vec<T>) -> Vec<T> {
    let new = old
        .iter()
        .zip(change)
        .map(|(old, it)| (*old + it).bounded());
    new.collect()
}

/// Keeps what the faces of a level have. The small faces of those that changed all take the new value. Returns whether there
/// is something.
///
/// # Arguments
///
/// * `relief` - The details.
/// * `meshes` - The mesh of the level without what is painted on the details, then with it.
/// * `squares` - Where its faces are in the details.
/// * `name` - The name of the values.
fn keep_faces<T: AttributeValue + PartialEq>(
    relief: &mut Relief,
    meshes: [&EditMesh; 2],
    squares: &Squares,
    name: &str,
) -> bool {
    let [plain, new] = meshes.map(|mesh| mesh.values::<T>(Domain::Face, name));
    let Some(new) = new else {
        relief.paint::<T>(Domain::Face, name, None);
        return false;
    };
    let old = of_faces::<T>(relief, squares, name);
    if old.as_deref().or(plain) == Some(new) {
        return true;
    }
    let faces: Vec<_> = squares.faces().collect();
    let sides = [relief.level_count(), squares.level()].map(|level| Relief::side(level) - 1);
    let count = faces.len() / sides[1].pow(2) * sides[0].pow(2);
    let face = |cell| faces[coarser(cell, sides)] as usize;
    let before = relief.painted::<T>(Domain::Face, name);
    let painted = (0..count).map(|cell| {
        let face = face(cell);
        let kept = before
            .zip(old.as_ref())
            .filter(|(_, old)| old[face] == new[face]);
        kept.map_or(new[face], |(before, _)| before[cell])
    });
    let painted = painted.collect();
    relief.paint(Domain::Face, name, Some(painted));
    true
}

/// The cell of a coarser square that a cell is in.
///
/// # Arguments
///
/// * `index` - The place in all the squares.
/// * `sides` - How many there are along a side now, then in the coarser squares.
fn coarser(index: usize, sides: [usize; 2]) -> usize {
    let [side, coarse_side] = sides;
    let steps = side / coarse_side;
    let (square, inside) = (index / side.pow(2), index % side.pow(2));
    let (row, column) = (inside / side, inside % side);
    square * coarse_side.pow(2) + row / steps * coarse_side + column / steps
}

/// The numbers of the points of a finer level, or of the same one, between those of a level.
///
/// # Arguments
///
/// * `values` - Those of the level.
/// * `level` - The level.
/// * `fine` - The finer one.
fn stretched<T: Smooth>(values: &[T], level: u32, fine: u32) -> Vec<T> {
    let (side, fine_side) = (Relief::side(level), Relief::side(fine));
    let steps = 1 << (fine - level);
    let squares = values.chunks_exact(side.pow(2)).flat_map(|square| {
        (0..fine_side.pow(2)).map(move |index| {
            let place = [index % fine_side, index / fine_side];
            let [[column, right], [row, down]] = place.map(|it| {
                let first = (it / steps).min(side - 2);
                [first as f32, (it - first * steps) as f32 / steps as f32]
            });
            let at = |across: usize, below: usize| {
                square[(row as usize + below) * side + column as usize + across]
            };
            let line = |below| at(0, below) * (1.0 - right) + at(1, below) * right;
            line(0) * (1.0 - down) + line(1) * down
        })
    });
    squares.collect()
}

/// The numbers of the points of a coarser level, or of the same one.
///
/// # Arguments
///
/// * `values` - Those of the level.
/// * `level` - The level.
/// * `coarse` - The coarser one.
fn shrunk<T: Smooth>(values: &[T], level: u32, coarse: u32) -> Vec<T> {
    let sides = [coarse, level].map(Relief::side);
    let count = values.len() / Relief::points(level) * Relief::points(coarse);
    let steps = 1 << (level - coarse);
    let points = (0..count).map(|index| values[finer(index, sides, steps)]);
    points.collect()
}

/// The same mesh with flat levels after the others, or without the last ones. What is painted stays.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `count` - How many levels it has then.
pub fn with_level_count(mesh: &EditMesh, count: u32) -> EditMesh {
    let old = mesh.relief().cloned().unwrap_or_default();
    let mut relief = old.clone();
    relief.set_level_count(count, mesh.count(Domain::Corner));
    if count > 0 && old.level_count() > 0 {
        resize_points::<f32>(&old, &mut relief, names::MASK);
        resize_points::<Vec4>(&old, &mut relief, names::COLOR);
        resize_faces::<i32>(&old, &mut relief, names::GROUP);
        resize_faces::<bool>(&old, &mut relief, names::HIDDEN);
    }
    with_relief(mesh.clone(), relief)
}

/// Copies numbers to details with another number of levels.
///
/// # Arguments
///
/// * `old` - What has the numbers.
/// * `new` - What gets them.
/// * `name` - The name of the numbers.
fn resize_points<T: Smooth>(old: &Relief, new: &mut Relief, name: &str) {
    let Some(values) = old.painted::<T>(Domain::Vertex, name) else {
        return;
    };
    let [before, after] = [old.level_count(), new.level_count()];
    let values = match after >= before {
        true => stretched(values, before, after),
        false => shrunk(values, before, after),
    };
    new.paint(Domain::Vertex, name, Some(values));
}

/// Copies what the small faces have to details with another number of levels.
///
/// # Arguments
///
/// * `old` - What has the values.
/// * `new` - What gets them.
/// * `name` - The name of the values.
fn resize_faces<T: AttributeValue>(old: &Relief, new: &mut Relief, name: &str) {
    let Some(values) = old.painted::<T>(Domain::Face, name) else {
        return;
    };
    let [before, after] = [old.level_count(), new.level_count()];
    let [old_side, side] = [before, after].map(|level| Relief::side(level) - 1);
    let count = values.len() / old_side.pow(2) * side.pow(2);
    let place = |cell| match after >= before {
        true => coarser(cell, [side, old_side]),
        false => finer(cell, [side, old_side], old_side / side),
    };
    let values = (0..count).map(|cell| values[place(cell)]).collect();
    new.paint(Domain::Face, name, Some(values));
}

/// The same mesh, with details that have what was painted on another one.
///
/// # Arguments
///
/// * `old` - What was painted.
/// * `mesh` - What gets it. It has details.
/// * `vertices` - The vertex of the old mesh at each point of the last level.
/// * `faces` - The face of the old mesh at each cell of the last level.
pub fn taken_from(old: &EditMesh, mesh: EditMesh, vertices: &[u32], faces: &[u32]) -> EditMesh {
    let by_vertex = by_vertex(old);
    let old = by_vertex.as_ref().unwrap_or(old);
    let Some(mut relief) = mesh.relief().cloned() else {
        return mesh;
    };
    copy::<f32>(old, &mut relief, (Domain::Vertex, names::MASK), vertices);
    copy::<Vec4>(old, &mut relief, (Domain::Vertex, names::COLOR), vertices);
    copy::<i32>(old, &mut relief, (Domain::Face, names::GROUP), faces);
    copy::<bool>(old, &mut relief, (Domain::Face, names::HIDDEN), faces);
    with_relief(mesh, relief)
}

/// Copies some values of a mesh to details, if it has them.
///
/// # Arguments
///
/// * `mesh` - What has the values.
/// * `relief` - What gets them.
/// * `values` - What has a value, and the name of the values.
/// * `elements` - The element of the mesh at each place of the last level.
fn copy<T: AttributeValue>(
    mesh: &EditMesh,
    relief: &mut Relief,
    values: (Domain, &str),
    elements: &[u32],
) {
    let (domain, name) = values;
    if let Some(values) = mesh.values::<T>(domain, name) {
        let values = elements.iter().map(|element| values[*element as usize]);
        relief.paint(domain, name, Some(values.collect()));
    }
}

/// A mesh without its details, but with what is painted on them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn base_of(mesh: &EditMesh) -> EditMesh {
    let mut base = mesh.without_relief();
    let Some(relief) = mesh.relief() else {
        return base;
    };
    show_base::<f32>(&mut base, relief, names::MASK);
    show_base::<Vec4>(&mut base, relief, names::COLOR);
    if let Some(groups) = of_base_faces::<i32>(mesh, relief, names::GROUP) {
        store(&mut base, Domain::Face, names::GROUP, groups);
    }
    if let Some(hidden) = of_base_faces::<bool>(mesh, relief, names::HIDDEN) {
        hide_faces(&mut base, &Topology::new(mesh), &hidden);
    }
    base
}

/// Puts numbers of the details on the vertices of the mesh that has them, if there are some.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `relief` - Its details.
/// * `name` - The name of the numbers.
fn show_base<T: Smooth>(mesh: &mut EditMesh, relief: &Relief, name: &str) {
    let Some(painted) = relief.painted::<T>(Domain::Vertex, name) else {
        return;
    };
    let points = Relief::points(relief.level_count());
    let values = means(mesh, |corner| painted[corner as usize * points]);
    mesh.remove_values(Domain::Corner, name);
    store(mesh, Domain::Vertex, name, values);
}

/// What the faces of a mesh have in its details, or `None` if there is nothing.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `relief` - Its details.
/// * `name` - The name of the values.
fn of_base_faces<T: AttributeValue>(
    mesh: &EditMesh,
    relief: &Relief,
    name: &str,
) -> Option<Vec<T>> {
    let painted = relief.painted::<T>(Domain::Face, name)?;
    let cells = Relief::cells(relief.level_count());
    let first = |face: FaceCorners| painted[face.indices().start as usize * cells];
    Some(mesh.faces().map(first).collect())
}

/// The details of a mesh, once the user changed what [`base_of`] gave. What they painted goes on the details that have
/// something of the same kind.
///
/// # Arguments
///
/// * `mesh` - The mesh with its details, as it was before.
/// * `sculpted` - What the user made. It still has the same faces.
pub fn with_base(mesh: &EditMesh, sculpted: &EditMesh) -> EditMesh {
    let Some(mut relief) = mesh.relief().cloned() else {
        return sculpted.clone();
    };
    let before = base_of(mesh);
    let by_vertex = by_vertex(sculpted);
    let after = by_vertex.as_ref().unwrap_or(sculpted);
    keep_base::<f32>(&mut relief, [&before, after], names::MASK);
    keep_base::<Vec4>(&mut relief, [&before, after], names::COLOR);
    keep_base_faces::<i32>(&mut relief, [&before, after], names::GROUP);
    keep_base_faces::<bool>(&mut relief, [&before, after], names::HIDDEN);
    with_relief(sculpted.clone(), relief)
}

/// Changes the numbers of the details as those of the vertices did.
///
/// # Arguments
///
/// * `relief` - The details.
/// * `meshes` - The mesh below them before, then after.
/// * `name` - The name of the numbers.
fn keep_base<T: Smooth>(relief: &mut Relief, meshes: [&EditMesh; 2], name: &str) {
    let Some(painted) = relief.painted::<T>(Domain::Vertex, name) else {
        return;
    };
    let [before, after] = meshes.map(|mesh| mesh.values::<T>(Domain::Vertex, name));
    let Some((before, after)) = before.zip(after) else {
        return relief.paint::<T>(Domain::Vertex, name, None);
    };
    if before == after {
        return;
    }
    let change = |vertex: u32| after[vertex as usize] - before[vertex as usize];
    let change: Vec<_> = first_points(meshes[0], change);
    let change = stretched(&change, 1, relief.level_count());
    let painted = changed(painted, change);
    relief.paint(Domain::Vertex, name, Some(painted));
}

/// The numbers of the points of the first level, between those of the vertices.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `value` - The one of a vertex.
fn first_points<T: Smooth>(mesh: &EditMesh, value: impl Fn(u32) -> T) -> Vec<T> {
    let mut points = Vec::with_capacity(mesh.count(Domain::Corner) * Relief::points(1));
    for face in mesh.faces() {
        let values: Vec<_> = face.vertices().map(&value).collect();
        let count = values.len();
        let sum = values.iter().fold(T::default(), |sum, value| sum + *value);
        for (index, own) in values.iter().enumerate() {
            let sides = [index + 1, index + count - 1].map(|side| values[side % count]);
            let [next, previous] = sides.map(|side| (*own + side) * 0.5);
            points.extend([*own, next, previous, sum * (1.0 / count as f32)]);
        }
    }
    points
}

/// Gives what the faces of the mesh have now to the details over those that changed.
///
/// # Arguments
///
/// * `relief` - The details.
/// * `meshes` - The mesh below them before, then after.
/// * `name` - The name of the values.
fn keep_base_faces<T: AttributeValue + PartialEq>(
    relief: &mut Relief,
    meshes: [&EditMesh; 2],
    name: &str,
) {
    let Some(painted) = relief.painted::<T>(Domain::Face, name) else {
        return;
    };
    let [before, after] = meshes.map(|mesh| mesh.values::<T>(Domain::Face, name));
    let Some(after) = after else {
        return relief.paint::<T>(Domain::Face, name, None);
    };
    if before == Some(after) {
        return;
    }
    let cells = Relief::cells(relief.level_count());
    let mut painted = painted.to_vec();
    for (index, face) in meshes[0].faces().enumerate() {
        if before.is_none_or(|before| before[index] != after[index]) {
            let corners = face.indices();
            painted[corners.start as usize * cells..corners.end as usize * cells]
                .fill(after[index]);
        }
    }
    relief.paint(Domain::Face, name, Some(painted));
}

/// The same mesh with other details.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `relief` - The details, for as many corners.
fn with_relief(mut mesh: EditMesh, relief: Relief) -> EditMesh {
    let fits = mesh.set_relief(Some(relief));
    fits.expect("the faces are the same");
    mesh
}

/// The mean of what the corners around each vertex have.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `value` - What a corner has.
fn means<T: Smooth>(mesh: &EditMesh, value: impl Fn(u32) -> T) -> Vec<T> {
    let mut sums = vec![(T::default(), 0.0); mesh.count(Domain::Vertex)];
    for corner in 0..mesh.count(Domain::Corner) as u32 {
        let (sum, count) = &mut sums[mesh.corner_vertex(corner) as usize];
        *sum = *sum + value(corner);
        *count += 1.0;
    }
    let means = sums.into_iter();
    means
        .map(|(sum, count)| sum * (1.0 / f32::max(count, 1.0)))
        .collect()
}
