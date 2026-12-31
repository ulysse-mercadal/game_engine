use crate::groups::Groups;
use crate::islands::{fold, is_same_fold, is_same_place, islands_in_map};
use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::Vec2;
use std::collections::BTreeMap;

/// What the user can pick in the image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Element {
    #[default]
    Point,
    Edge,
    Face,
    Island,
}

/// The texture coordinates of some faces, as the user sees them: corners of the same vertex that
/// are at the same place are a single point.
#[derive(Clone, Debug, Default)]
pub struct UvPoints {
    /// Where each point is.
    pub places: Vec<Vec2>,
    /// The corners of each point.
    pub corners: Vec<Vec<u32>>,
    /// The point of each corner of the mesh. `u32::MAX` for the other faces.
    points: Vec<u32>,
    faces: Vec<u32>,
    /// Each one once, even if two faces have it.
    sides: Vec<Side>,
}

/// A side of faces in the image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
    pub points: [u32; 2],
    /// Whether the image is cut there, though the surface goes on.
    pub is_cut: bool,
}

/// The corners to bring together, by the islands that they are in.
type Links = BTreeMap<usize, BTreeMap<usize, Vec<[u32; 2]>>>;

impl UvPoints {
    /// Groups the corners that are at the same place in the image, and next to each other.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    /// * `topology` - How the faces and the edges of the mesh touch.
    /// * `uvs` - The texture coordinates of every corner of the mesh.
    /// * `faces` - The faces that are shown.
    pub fn new(mesh: &EditMesh, topology: &Topology, uvs: &[Vec2], faces: &[u32]) -> Self {
        let mut found = Self {
            points: vec![u32::MAX; mesh.count(Domain::Corner)],
            faces: faces.to_vec(),
            ..Self::default()
        };
        let mut around: Vec<Vec<u32>> = vec![Vec::new(); mesh.count(Domain::Vertex)];
        for corner in faces.iter().flat_map(|face| mesh.face(*face).indices()) {
            let uv = uvs[corner as usize];
            let around = &mut around[mesh.corner_vertex(corner) as usize];
            let same = around.iter().copied();
            let mut same = same.filter(|point| is_same_place(found.places[*point as usize], uv));
            let point = same.next().unwrap_or(found.places.len() as u32);
            if point as usize == found.places.len() {
                found.places.push(uv);
                found.corners.push(Vec::new());
                around.push(point);
            }
            found.points[corner as usize] = point;
            found.corners[point as usize].push(corner);
        }
        found.sides = found.find_sides(mesh, topology, uvs);
        found
    }

    /// The sides of the faces, each one once.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    /// * `topology` - How the faces and the edges of the mesh touch.
    /// * `uvs` - The texture coordinates of every corner of the mesh.
    fn find_sides(&self, mesh: &EditMesh, topology: &Topology, uvs: &[Vec2]) -> Vec<Side> {
        let mut sides = Vec::new();
        for corner in self
            .faces
            .iter()
            .flat_map(|face| mesh.face(*face).indices())
        {
            let next = topology.next(corner);
            let fold = fold(mesh, topology, mesh.corner_edge(corner));
            let is_together = fold.is_some_and(|fold| is_same_fold(uvs, &fold));
            let points = [corner, next].map(|corner| self.points[corner as usize]);
            let other = fold.map(|fold| fold.ends[0]);
            let other = other.and_then(|ends| {
                ends.into_iter()
                    .find(|it| topology.corner_face(*it) != topology.corner_face(corner))
            });
            let is_shown = other.is_some_and(|other| self.points[other as usize] != u32::MAX);
            let is_second = other.is_some_and(|other| other < corner);
            if !(is_together && is_shown && is_second) {
                sides.push(Side {
                    points,
                    is_cut: fold.is_some() && !is_together,
                });
            }
        }
        sides
    }

    /// The sides of the faces, each one once.
    pub fn sides(&self) -> &[Side] {
        &self.sides
    }

    /// The faces that are shown.
    pub fn faces(&self) -> &[u32] {
        &self.faces
    }

    /// The points around a face that is shown.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    /// * `face` - Its number in the mesh.
    pub fn face_points<'a>(
        &'a self,
        mesh: &EditMesh,
        face: u32,
    ) -> impl Iterator<Item = u32> + Clone + 'a {
        let corners = mesh.face(face).indices();
        corners.map(|corner| self.points[corner as usize])
    }

    /// The points that have a corner in this list.
    ///
    /// # Arguments
    ///
    /// * `corners` - Whether each corner of the mesh is in the list.
    pub fn of_corners(&self, corners: &[bool]) -> Vec<bool> {
        let points = self.corners.iter();
        let is_in = |own: &Vec<u32>| own.iter().any(|corner| corners[*corner as usize]);
        points.map(is_in).collect()
    }

    /// Changes a list of corners for those that are shown.
    ///
    /// # Arguments
    ///
    /// * `points` - Whether each point is in the list.
    /// * `corners` - Whether each corner of the mesh is in the list. It is changed.
    pub fn write_corners(&self, points: &[bool], corners: &mut [bool]) {
        for (own, is_in) in self.corners.iter().zip(points) {
            own.iter()
                .for_each(|corner| corners[*corner as usize] = *is_in);
        }
    }

    /// Changes the texture coordinates to these places.
    ///
    /// # Arguments
    ///
    /// * `places` - The new place of each point.
    /// * `uvs` - The texture coordinates of every corner of the mesh.
    pub fn write_places(&self, places: &[Vec2], uvs: &mut [Vec2]) {
        for (own, place) in self.corners.iter().zip(places) {
            own.iter().for_each(|corner| uvs[*corner as usize] = *place);
        }
    }

    /// The points of what is the closest to a place, no further than `distance`.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    /// * `topology` - How the faces and the edges of the mesh touch.
    /// * `element` - What the user works on, from points to islands.
    /// * `place` - In texture coordinates.
    /// * `stretch` - How large the image is on the screen, where distances are compared.
    /// * `distance` - On the screen.
    pub fn pick(
        &self,
        mesh: &EditMesh,
        topology: &Topology,
        element: Element,
        place: Vec2,
        stretch: Vec2,
        distance: f32,
    ) -> Vec<u32> {
        let mouse = place * stretch;
        let shown = |point: u32| self.places[point as usize] * stretch;
        let found = match element {
            Element::Point => {
                let points = (0..self.places.len() as u32).map(|point| vec![point]);
                closest(points, |points| shown(points[0]).distance(mouse), distance)
            }
            Element::Edge => {
                let sides = self.sides.iter().map(|side| side.points.to_vec());
                let away = |points: &Vec<u32>| {
                    let [a, b] = [0, 1].map(|end| shown(points[end]));
                    distance_to_line(mouse, a, b)
                };
                closest(sides, away, distance)
            }
            Element::Face | Element::Island => {
                let mut faces = self.faces.iter().copied();
                let face = faces.find(|face| self.is_in_face(mesh, *face, place));
                match (face, element) {
                    (Some(face), Element::Face) => Some(self.face_points(mesh, face).collect()),
                    (Some(face), _) => return self.island_of(mesh, topology, face),
                    (None, _) => None,
                }
            }
        };
        found.unwrap_or_default()
    }

    /// Whether a place is inside a face, in the image.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    /// * `face` - Its number in the mesh.
    /// * `place` - In texture coordinates.
    fn is_in_face(&self, mesh: &EditMesh, face: u32, place: Vec2) -> bool {
        let points = self.face_points(mesh, face);
        let places = points.map(|point| self.places[point as usize]);
        let nexts = places.clone().cycle().skip(1);
        let crossed = places.zip(nexts).filter(|(a, b)| {
            (a.y <= place.y) != (b.y <= place.y)
                && place.x < a.x + (b.x - a.x) * (place.y - a.y) / (b.y - a.y)
        });
        crossed.count() % 2 == 1
    }

    /// The points of the island that has a face.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    /// * `topology` - How the faces and the edges of the mesh touch.
    /// * `face` - Its number in the mesh.
    fn island_of(&self, mesh: &EditMesh, topology: &Topology, face: u32) -> Vec<u32> {
        let islands = self.islands(mesh, topology);
        let mut islands = islands.into_iter();
        let faces = islands
            .find(|island| island.contains(&face))
            .unwrap_or_default();
        self.points_of(mesh, &faces)
    }

    /// The points of some faces, each one once.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    /// * `faces` - Their numbers in the mesh.
    fn points_of(&self, mesh: &EditMesh, faces: &[u32]) -> Vec<u32> {
        let points = faces.iter().flat_map(|face| self.face_points(mesh, *face));
        let mut points: Vec<_> = points.collect();
        points.sort_unstable();
        points.dedup();
        points
    }

    /// The faces that are shown, by island.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    /// * `topology` - How the faces and the edges of the mesh touch.
    fn islands(&self, mesh: &EditMesh, topology: &Topology) -> Vec<Vec<u32>> {
        islands_in_map(mesh, topology, &self.uvs(mesh), &self.faces)
    }

    /// The texture coordinates of every corner of the mesh. Those that are not shown are at (0,
    /// 0).
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    fn uvs(&self, mesh: &EditMesh) -> Vec<Vec2> {
        let mut uvs = vec![Vec2::ZERO; mesh.count(Domain::Corner)];
        self.write_places(&self.places, &mut uvs);
        uvs
    }

    /// The whole islands that have a point in this list.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    /// * `topology` - How the faces and the edges of the mesh touch.
    /// * `points` - Whether each point is in the list.
    pub fn linked(&self, mesh: &EditMesh, topology: &Topology, points: &[bool]) -> Vec<bool> {
        let mut linked = vec![false; self.places.len()];
        for faces in self.islands(mesh, topology) {
            let own = self.points_of(mesh, &faces);
            if own.iter().any(|point| points[*point as usize]) {
                own.iter().for_each(|point| linked[*point as usize] = true);
            }
        }
        linked
    }

    /// The points in a rectangle, with what goes with them: a face needs its middle in it.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    /// * `topology` - How the faces and the edges of the mesh touch.
    /// * `element` - What the user works on, from points to islands.
    /// * `low` - The lowest corner of the rectangle, in texture coordinates.
    /// * `high` - Its highest corner.
    pub fn in_box(
        &self,
        mesh: &EditMesh,
        topology: &Topology,
        element: Element,
        [low, high]: [Vec2; 2],
    ) -> Vec<bool> {
        let is_in = |place: Vec2| place.cmpge(low).all() && place.cmple(high).all();
        let mut found = vec![false; self.places.len()];
        match element {
            Element::Point | Element::Island => {
                let places = found.iter_mut().zip(&self.places);
                places.for_each(|(found, place)| *found = is_in(*place));
            }
            Element::Edge => {
                for side in &self.sides {
                    let ends = side.points.map(|point| self.places[point as usize]);
                    if ends.into_iter().all(is_in) {
                        side.points.iter().for_each(|it| found[*it as usize] = true);
                    }
                }
            }
            Element::Face => {
                for face in &self.faces {
                    let points = self.face_points(mesh, *face);
                    let places = points.clone().map(|point| self.places[point as usize]);
                    let middle = places.sum::<Vec2>() / points.clone().count() as f32;
                    if is_in(middle) {
                        points.for_each(|point| found[point as usize] = true);
                    }
                }
            }
        }
        match element {
            Element::Island => self.linked(mesh, topology, &found),
            _ => found,
        }
    }

    /// Brings islands next to those that they touch on the surface, along the sides whose points
    /// are in this list, and joins them. A cut inside an island is closed too. The largest island of each group stays in place.
    /// Returns the new places of the corners, or `None` if nothing can be joined.
    /// One of the two sides of an edge is enough, since the user may only see that one as
    /// selected.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    /// * `topology` - How the faces and the edges of the mesh touch.
    /// * `points` - Whether each point is in the list.
    pub fn stitch(
        &self,
        mesh: &EditMesh,
        topology: &Topology,
        points: &[bool],
    ) -> Option<Vec<Vec2>> {
        let mut uvs = self.uvs(mesh);
        let mut islands = self.islands(mesh, topology);
        islands.sort_by_key(|faces| std::cmp::Reverse(faces.len()));
        let links = self.links(mesh, topology, points, &islands);
        if links.is_empty() {
            return None;
        }
        bring_islands(mesh, &islands, &links, &mut uvs);
        let pairs = links.values().flat_map(BTreeMap::values).flatten();
        self.join(pairs.copied(), &mut uvs);
        Some(uvs)
    }

    /// The corners to bring together where the image is cut, between islands or inside one.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    /// * `topology` - How the faces and the edges of the mesh touch.
    /// * `points` - Whether each point is selected.
    /// * `islands` - The faces of each island.
    fn links(
        &self,
        mesh: &EditMesh,
        topology: &Topology,
        points: &[bool],
        islands: &[Vec<u32>],
    ) -> Links {
        let mut island_of = vec![usize::MAX; mesh.count(Domain::Face)];
        for (island, faces) in islands.iter().enumerate() {
            faces
                .iter()
                .for_each(|face| island_of[*face as usize] = island);
        }
        let is_chosen = |corner: u32| {
            let point = self.points[corner as usize];
            point != u32::MAX && points[point as usize]
        };
        let mut links = Links::new();
        for edge in 0..mesh.count(Domain::Edge) as u32 {
            let Some(fold) = fold(mesh, topology, edge) else {
                continue;
            };
            let [one, other] = fold.faces.map(|face| island_of[face as usize]);
            let sides = [0, 1].map(|side| fold.ends.iter().all(|ends| is_chosen(ends[side])));
            let mut ends = fold.ends.iter();
            let is_cut = ends.any(|[a, b]| self.points[*a as usize] != self.points[*b as usize]);
            let is_shown = one.max(other) != usize::MAX;
            if is_cut && is_shown && sides.contains(&true) {
                let to = links.entry(one).or_default().entry(other).or_default();
                to.extend(fold.ends);
                let back = links.entry(other).or_default().entry(one).or_default();
                back.extend(fold.ends.map(|[a, b]| [b, a]));
            }
        }
        links
    }

    /// Puts corners that face each other at the same place, with all those that were already
    /// with them.
    ///
    /// # Arguments
    ///
    /// * `pairs` - The corners that face each other.
    /// * `uvs` - The texture coordinates of every corner of the mesh.
    fn join(&self, pairs: impl Iterator<Item = [u32; 2]>, uvs: &mut [Vec2]) {
        let mut groups = Groups::new(self.places.len());
        for [a, b] in pairs {
            groups.join(self.points[a as usize], self.points[b as usize]);
        }
        let points: Vec<_> = (0..self.places.len() as u32).collect();
        for points in groups.lists(&points).into_iter().filter(|it| it.len() > 1) {
            let corners = points
                .iter()
                .flat_map(|point| &self.corners[*point as usize]);
            let places = points
                .iter()
                .map(|point| uvs[self.corners[*point as usize][0] as usize]);
            let middle = places.sum::<Vec2>() / points.len() as f32;
            corners.for_each(|corner| uvs[*corner as usize] = middle);
        }
    }
}

/// Moves the islands that are linked next to each other, starting from the largest ones.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `islands` - The faces of each island, the largest first.
/// * `links` - Where they touch.
/// * `uvs` - The texture coordinates of every corner of the mesh.
fn bring_islands(mesh: &EditMesh, islands: &[Vec<u32>], links: &Links, uvs: &mut [Vec2]) {
    let mut is_placed = vec![false; islands.len()];
    for start in links.keys() {
        if std::mem::replace(&mut is_placed[*start], true) {
            continue;
        }
        let mut waiting = vec![*start];
        while let Some(still) = waiting.pop() {
            for (moved, pairs) in &links[&still] {
                let places = pairs.iter();
                let places = places.map(|pair| pair.map(|corner| uvs[corner as usize]));
                let bring = similarity(&places.collect::<Vec<_>>());
                let Some(bring) = bring.filter(|_| !is_placed[*moved]) else {
                    continue;
                };
                let faces = islands[*moved].iter();
                let corners = faces.flat_map(|it| mesh.face(*it).indices());
                corners.for_each(|corner| uvs[corner as usize] = bring(uvs[corner as usize]));
                is_placed[*moved] = true;
                waiting.push(*moved);
            }
        }
    }
}

/// The closest item, if one is close enough.
///
/// # Arguments
///
/// * `items` - The points of each item.
/// * `away` - How far an item is.
/// * `limit` - How far it can be.
fn closest(
    items: impl Iterator<Item = Vec<u32>>,
    away: impl Fn(&Vec<u32>) -> f32,
    limit: f32,
) -> Option<Vec<u32>> {
    let items = items.map(|item| (away(&item), item));
    let near = items.filter(|(away, _)| *away <= limit);
    let best = near.min_by(|a, b| a.0.total_cmp(&b.0));
    best.map(|(_, item)| item)
}

/// How far a place is from the closest point of a line.
///
/// # Arguments
///
/// * `place` - On the screen.
/// * `a` - One end of the line.
/// * `b` - The other end.
fn distance_to_line(place: Vec2, a: Vec2, b: Vec2) -> f32 {
    let along = (place - a).dot(b - a) / (b - a).length_squared().max(f32::MIN_POSITIVE);
    place.distance(a + (b - a) * along.clamp(0.0, 1.0))
}

/// The move, turn and size that best bring the second point of each pair on the first one.
/// `None` if the second points are all at the same place.
///
/// # Arguments
///
/// * `pairs` - Where each point has to go, then where it is.
fn similarity(pairs: &[[Vec2; 2]]) -> Option<impl Fn(Vec2) -> Vec2 + use<>> {
    let count = pairs.len() as f32;
    let sum = |index: usize| pairs.iter().map(|pair| pair[index]).sum::<Vec2>();
    let [to, from] = [sum(0) / count, sum(1) / count];
    let turns = pairs.iter().map(|[a, b]| {
        let [a, b] = [*a - to, *b - from];
        Vec2::new(b.dot(a), b.perp_dot(a))
    });
    let size: f32 = pairs.iter().map(|[_, b]| b.distance_squared(from)).sum();
    let turn = turns.sum::<Vec2>() / size;
    (turn.is_finite() && turn != Vec2::ZERO)
        .then_some(move |place: Vec2| to + turn.rotate(place - from))
}
