use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Vec2, Vec3};
use uv_types::{Element, UvPoints};

/// Three squares in a row. The last one lies apart in the image, turned and twice as large.
struct Strip {
    mesh: EditMesh,
    topology: Topology,
    points: UvPoints,
}

impl Strip {
    fn new() -> Self {
        let positions = (0..8).map(|it| Vec3::new((it / 2) as f32, (it % 2) as f32, 0.0));
        let faces = [0, 2, 4].map(|it| vec![it, it + 2, it + 3, it + 1]);
        let mesh = EditMesh::new(positions.collect(), &faces, &[]).unwrap();
        let topology = Topology::new(&mesh);
        let uvs = (0..12).map(|corner| {
            let place = mesh.position(mesh.corner_vertex(corner)).truncate() * 0.1;
            match corner >= 8 {
                true => Vec2::new(0.9, 0.5) + (place - 0.2).perp() * 2.0,
                false => place,
            }
        });
        let uvs: Vec<_> = uvs.collect();
        let points = UvPoints::new(&mesh, &topology, &uvs, &[0, 1, 2]);
        Self {
            mesh,
            topology,
            points,
        }
    }

    /// The places of the points under the mouse, in order.
    ///
    /// # Arguments
    ///
    /// * `element` - What the user works on, from points to islands.
    /// * `place` - Where the mouse is, in texture coordinates.
    fn pick(&self, element: Element, place: Vec2) -> Vec<Vec2> {
        self.pick_stretched(element, place, Vec2::ONE, 0.02)
    }

    /// The same in an image that is not a square.
    ///
    /// # Arguments
    ///
    /// * `element` - What the user works on, from points to islands.
    /// * `place` - Where the mouse is, in texture coordinates.
    /// * `stretch` - The size of the image on the screen.
    /// * `distance` - How far things can be, on the screen.
    fn pick_stretched(
        &self,
        element: Element,
        place: Vec2,
        stretch: Vec2,
        distance: f32,
    ) -> Vec<Vec2> {
        let Self { mesh, topology, .. } = self;
        let picked = self
            .points
            .pick(mesh, topology, element, place, stretch, distance);
        let places = picked.into_iter().map(|it| self.points.places[it as usize]);
        places.collect()
    }
}

/// Seven sides for the two that are together, and four for the last one.
#[test]
fn corners_at_the_same_place_are_one_point() {
    let strip = Strip::new();
    assert_eq!(strip.points.places.len(), 6 + 4);
    assert_eq!(strip.points.sides().len(), 11);
    let cuts = strip.points.sides().iter().filter(|side| side.is_cut);
    assert_eq!(cuts.count(), 2);
}

#[test]
fn what_is_under_the_mouse_is_picked() {
    let strip = Strip::new();
    let near = Vec2::new(0.11, 0.095);
    assert_eq!(strip.pick(Element::Point, near), [Vec2::splat(0.1)]);
    assert!(strip.pick(Element::Point, Vec2::splat(0.05)).is_empty());
    let side = strip.pick(Element::Edge, Vec2::new(0.05, 0.005));
    assert_eq!(side, [Vec2::ZERO, Vec2::new(0.1, 0.0)]);
    let inside = Vec2::splat(0.05);
    assert_eq!(strip.pick(Element::Face, inside).len(), 4);
    assert_eq!(strip.pick(Element::Island, inside).len(), 6);
    assert!(strip.pick(Element::Face, Vec2::splat(0.4)).is_empty());
}

/// The image is eight times as wide as it is high.
#[test]
fn distances_are_those_of_the_screen() {
    let strip = Strip::new();
    let pick = |element, place: [f32; 2], distance| {
        strip.pick_stretched(element, place.into(), Vec2::new(800.0, 100.0), distance)
    };
    let nothing: [Vec2; 0] = [];
    assert_eq!(pick(Element::Point, [-0.05, 0.0], 10.0), nothing);
    assert_eq!(pick(Element::Edge, [-0.05, 0.05], 10.0), nothing);
    let above = [0.05, -0.08];
    assert_eq!(pick(Element::Edge, above, 10.0).len(), 2);
    let near = pick(Element::Point, [0.04, 0.09], 50.0);
    assert_eq!(near, [Vec2::new(0.0, 0.1)]);
    let below = pick(Element::Edge, [0.04, 0.055], 10.0);
    assert_eq!(below, [Vec2::splat(0.1), Vec2::new(0.0, 0.1)]);
}

#[test]
fn a_rectangle_takes_what_is_in_it() {
    let Strip {
        mesh,
        topology,
        points,
    } = Strip::new();
    let count = |element, low: [f32; 2], high: [f32; 2]| {
        let corners = [low.into(), high.into()];
        let found = points.in_box(&mesh, &topology, element, corners);
        found.iter().filter(|is_in| **is_in).count()
    };
    assert_eq!(count(Element::Point, [-0.1, -0.1], [0.05, 0.2]), 2);
    assert_eq!(count(Element::Edge, [-0.1, -0.1], [0.05, 0.2]), 2);
    assert_eq!(count(Element::Face, [-0.1, -0.1], [0.05, 0.2]), 4);
    assert_eq!(count(Element::Island, [-0.1, -0.1], [0.05, 0.2]), 6);
    assert_eq!(count(Element::Face, [0.06, 0.0], [0.09, 0.2]), 0);
}

/// Only what the user sees at the right of the first island.
#[test]
fn an_island_is_stitched_to_its_neighbor() {
    let Strip {
        mesh,
        topology,
        points,
    } = Strip::new();
    let chosen = points
        .places
        .iter()
        .map(|place| (place.x - 0.2).abs() < 1e-4);
    let chosen: Vec<_> = chosen.collect();
    let uvs = points.stitch(&mesh, &topology, &chosen).unwrap();
    for corner in 0..mesh.count(Domain::Corner) as u32 {
        let expected = mesh.position(mesh.corner_vertex(corner)).truncate() * 0.1;
        let found = uvs[corner as usize];
        assert!(found.distance(expected) < 1e-5, "{found} {expected}");
    }
    let joined = UvPoints::new(&mesh, &topology, &uvs, &[0, 1, 2]);
    assert_eq!(joined.places.len(), 8);
    assert!(joined.stitch(&mesh, &topology, &[true; 8]).is_none());
    assert!(points.stitch(&mesh, &topology, &[false; 10]).is_none());
}

/// The middle of the first island: two faces have it.
#[test]
fn corners_follow_their_points() {
    let Strip {
        mut mesh, points, ..
    } = Strip::new();
    let mut corners = vec![false; 12];
    corners[1] = true;
    let chosen = points.of_corners(&corners);
    assert_eq!(chosen.iter().filter(|it| **it).count(), 1);
    points.write_corners(&chosen, &mut corners);
    assert_eq!(corners.iter().filter(|it| **it).count(), 2);
    let places: Vec<_> = points.places.iter().map(|place| *place + 1.0).collect();
    points.write_places(&places, mesh.values_mut(Domain::Corner, names::UV));
    let uvs = mesh.values::<Vec2>(Domain::Corner, names::UV).unwrap();
    assert_eq!(uvs[0], Vec2::ONE);
}

/// The four faces are around a point, and the image is cut between the first two only.
#[test]
fn a_cut_inside_an_island_is_closed() {
    let mut mesh = mesh_testing::grid(2);
    let topology = Topology::new(&mesh);
    let mut corners = mesh.face(0).indices();
    let is_at_end = |corner: &u32| mesh.position(mesh.corner_vertex(*corner)) == Vec3::X;
    let corner = corners.find(is_at_end).unwrap();
    let uvs = mesh.values_mut::<Vec2>(Domain::Corner, names::UV);
    uvs[corner as usize].x -= 0.2;
    let uvs = uvs.to_vec();
    let points = UvPoints::new(&mesh, &topology, &uvs, &[0, 1, 2, 3]);
    assert_eq!(points.places.len(), 10);
    let closed = points.stitch(&mesh, &topology, &[true; 10]).unwrap();
    let closed = UvPoints::new(&mesh, &topology, &closed, &[0, 1, 2, 3]);
    assert_eq!(closed.places.len(), 9);
}
