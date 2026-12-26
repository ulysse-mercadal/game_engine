use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Vec2, Vec3, Vec3Swizzles};
use mesh_detail_types::{Changed, Detail, DetailSurface};
use mesh_testing::{assert_closed, ball, cube, grid, volume};
use std::sync::Arc;

/// Cuts and merges to reach a length.
///
/// # Arguments
///
/// * `longest` - The longest edge.
fn to(longest: f32) -> Detail {
    Detail {
        longest,
        cuts: true,
        merges: true,
    }
}

/// A mesh with the same detail everywhere.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `detail` - How long the edges have to be.
fn even(mesh: EditMesh, detail: &Detail) -> EditMesh {
    let mut surface = DetailSurface::new(Arc::new(mesh));
    surface.refine_all(detail, |_, _| true);
    surface.mesh()
}

/// The lengths of the edges of a mesh, the shortest one first.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn lengths(mesh: &EditMesh) -> Vec<f32> {
    let edges = mesh.edges().iter();
    let lengths = edges.map(|[a, b]| mesh.position(*a).distance(mesh.position(*b)));
    let mut lengths: Vec<_> = lengths.collect();
    lengths.sort_by(f32::total_cmp);
    lengths
}

#[test]
fn long_edges_are_cut() {
    for shape in [cube(), ball(8)] {
        let fine = even(shape.clone(), &to(0.2));
        assert_closed(&fine);
        assert!((volume(&fine) - volume(&shape)).abs() < 0.02 * volume(&shape));
        assert!(fine.faces().all(|face| face.len() == 3));
        assert!(lengths(&fine).last().unwrap() <= &0.2);
    }
}

#[test]
fn short_edges_are_merged() {
    let dense = ball(48);
    let light = even(dense.clone(), &to(0.4));
    assert_closed(&light);
    assert!(light.count(Domain::Face) * 8 < dense.count(Domain::Face));
    assert!((volume(&light) - volume(&dense)).abs() < 0.06 * volume(&dense));
    let lengths = lengths(&light);
    let middle = lengths[lengths.len() / 2];
    assert!((0.16..=0.4).contains(&middle), "{middle}");
}

#[test]
fn only_one_of_both_can_be_wanted() {
    let cuts = Detail {
        merges: false,
        ..to(0.4)
    };
    let merges = Detail {
        cuts: false,
        ..to(0.4)
    };
    assert_eq!(even(ball(48), &cuts), ball(48));
    assert_eq!(even(cube(), &merges), cube());
}

#[test]
fn what_is_beside_stays_as_it_is() {
    let flat = grid(8);
    let mut surface = DetailSurface::new(Arc::new(flat.clone()));
    let is_left = |surface: &DetailSurface, triangle: u32| {
        let corners = surface.corners(triangle).unwrap();
        corners.iter().all(|corner| corner.x < 3.5)
    };
    let all: Vec<_> = (0..surface.count() as u32).collect();
    let changed = surface.refine(&all, &to(0.6), is_left);
    assert!(changed.edges > 0 && !changed.triangles.is_empty());
    let fine = surface.mesh();
    let squares = |mesh: &EditMesh| {
        let faces = mesh.faces().filter(|face| face.len() == 4);
        faces.count()
    };
    assert!(squares(&fine) > 0 && squares(&fine) < squares(&flat));
    let right = |mesh: &EditMesh| {
        let places = mesh.positions().iter().copied();
        let mut places: Vec<_> = places.filter(|place| place.x > 3.5).collect();
        places.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.z.total_cmp(&b.z)));
        places
    };
    assert_eq!(right(&fine), right(&flat));
}

#[test]
fn nothing_to_do_gives_the_same_mesh() {
    let mut surface = DetailSurface::new(Arc::new(ball(8)));
    assert_eq!(surface.mesh(), ball(8));
    let all: Vec<_> = (0..surface.count() as u32).collect();
    for longest in [0.0, -1.0, f32::NAN] {
        let changed = surface.refine(&all, &to(longest), |_, _| true);
        assert_eq!(changed, Changed::default());
    }
}

/// The line between two groups does not move, nor does the border of the mesh.
#[test]
fn lines_and_borders_stay() {
    let mut flat = grid(24);
    let faces = 0..flat.count(Domain::Face) as u32;
    let is_left: Vec<_> = faces.map(|face| flat.face_center(face).x < 12.0).collect();
    let groups = flat.values_mut::<i32>(Domain::Face, names::GROUP);
    for (group, is_left) in groups.iter_mut().zip(&is_left) {
        *group = i32::from(*is_left) + 1;
    }
    let area = |mesh: &EditMesh, group: i32| -> f32 {
        let faces = (0..mesh.count(Domain::Face) as u32).filter(|face| {
            let own: i32 = mesh.value(Domain::Face, names::GROUP, *face);
            own == group
        });
        faces.map(|face| mesh.face_area_normal(face).length()).sum()
    };
    let light = even(flat.clone(), &to(5.0));
    assert!(light.count(Domain::Face) * 2 < flat.count(Domain::Face));
    for group in [1, 2] {
        assert!((area(&light, group) - area(&flat, group)).abs() < 1e-3);
    }
}

/// The texture coordinates of the grid are its places.
#[test]
fn texture_coordinates_follow() {
    for longest in [0.3, 3.0] {
        let made = even(grid(8), &to(longest));
        let uv = made.values::<Vec2>(Domain::Corner, names::UV).unwrap();
        for (corner, uv) in (0..).zip(uv) {
            let place = made.position(made.corner_vertex(corner));
            assert!(uv.distance(place.xz()) < 0.05, "{uv} {place}");
        }
    }
}

#[test]
fn values_follow() {
    let mut ball = ball(16);
    let places = ball.positions().to_vec();
    let mask = ball.values_mut::<f32>(Domain::Vertex, names::MASK);
    for (mask, place) in mask.iter_mut().zip(&places) {
        *mask = place.y.midpoint(1.0);
    }
    for longest in [0.05, 0.5] {
        let made = even(ball.clone(), &to(longest));
        for (vertex, place) in (0..).zip(made.positions()) {
            let mask: f32 = made.value(Domain::Vertex, names::MASK, vertex);
            assert!(
                (mask - place.y.midpoint(1.0)).abs() < 0.08,
                "{mask} {place}"
            );
        }
    }
}

/// The light goes over the triangles as it does over the mesh that comes out of them.
#[test]
fn what_is_drawn_looks_like_the_result() {
    let mut shape = cube();
    shape.values_mut::<bool>(Domain::Face, names::SMOOTH)[..4].fill(true);
    shape.values_mut::<bool>(Domain::Edge, names::SHARP)[0] = true;
    let mut surface = DetailSurface::new(Arc::new(shape));
    for detail in [to(10.0), to(0.7)] {
        let detail = Detail {
            merges: false,
            ..detail
        };
        surface.refine_all(&detail, |_, _| true);
        let mesh = surface.mesh();
        let normals = mesh.corner_normals(&Topology::new(&mesh));
        let is_whole = mesh.faces().any(|face| face.len() > 3);
        for triangle in 0..surface.count() as u32 {
            let corners = surface.corners(triangle).unwrap();
            let middle = corners.iter().sum::<Vec3>() / 3.0;
            let looks = surface.look(triangle).unwrap();
            let gaps = corners.iter().zip(looks).map(|(place, look)| {
                let corners = 0..mesh.count(Domain::Corner) as u32;
                let close = corners.filter(|it| mesh.position(mesh.corner_vertex(*it)) == *place);
                let gaps = close.map(|it| normals[it as usize].distance(look.normal));
                gaps.fold(f32::MAX, f32::min)
            });
            let gap = gaps.fold(0.0, f32::max);
            let most = if is_whole { 0.2 } else { 1e-3 };
            assert!(gap < most, "{middle}: {gap}");
        }
    }
}

#[test]
fn edges_that_the_user_marked_stay() {
    let mut shape = cube();
    shape.values_mut::<bool>(Domain::Edge, names::SHARP)[0] = true;
    shape.values_mut::<f32>(Domain::Edge, names::CREASE)[5] = 0.5;
    let ends = shape.edges()[0].map(|end| shape.position(end));
    let fine = even(even(shape, &to(0.1)), &to(0.5));
    let sharp = fine.values::<bool>(Domain::Edge, names::SHARP).unwrap();
    let edges = fine.edges().iter().zip(sharp).filter(|(_, is_it)| **is_it);
    let mut length = 0.0;
    for (edge, _) in edges {
        let places = edge.map(|end| fine.position(end));
        for place in places {
            let along = place.distance(ends[0]) + place.distance(ends[1]);
            assert!((along - 2.0).abs() < 1e-4, "{place}");
        }
        length += places[0].distance(places[1]);
    }
    assert!((length - 2.0).abs() < 1e-4, "{length}");
    let creases = fine.values::<f32>(Domain::Edge, names::CREASE).unwrap();
    assert!(creases.contains(&0.5));
    assert!(creases.iter().all(|it| [0.0, 0.5].contains(it)));
}

#[test]
fn every_image_keeps_its_cuts() {
    let mut shape = grid(8);
    let faces = shape.count(Domain::Face) as u32;
    let sides: Vec<_> = (0..faces)
        .flat_map(|face| {
            let side = if shape.face_center(face).x < 4.0 {
                0.0
            } else {
                10.0
            };
            shape.face(face).indices().map(move |_| Vec2::splat(side))
        })
        .collect();
    shape
        .values_mut::<Vec2>(Domain::Corner, "other")
        .copy_from_slice(&sides);
    let light = even(shape, &to(4.0));
    assert!(light.count(Domain::Face) < 64);
    let all = light.values::<Vec2>(Domain::Corner, "other").unwrap();
    assert!(all.iter().all(|uv| uv.x < 1e-3 || uv.x > 9.999), "{all:?}");
}

/// What is not to be worked on does not change, even where it touches the rest.
#[test]
fn merging_leaves_the_faces_beside_as_they_are() {
    let shape = grid(16);
    let mut surface = DetailSurface::new(Arc::new(shape.clone()));
    let is_in = |surface: &DetailSurface, triangle| {
        let face = surface.face(triangle);
        face.is_some_and(|face| shape.face_center(face).x < 8.0)
    };
    surface.refine_all(&to(8.0), is_in);
    let light = surface.mesh();
    let whole = light.faces().filter(|face| face.len() == 4).count();
    assert_eq!(whole, 128);
    assert!(light.count(Domain::Face) < 200);
}

#[test]
fn an_edge_too_short_for_numbers_is_not_cut() {
    let mut shape = cube();
    for place in shape.positions_mut() {
        *place = *place * 0.5 + 1e7;
    }
    assert!(even(shape, &to(0.01)).count(Domain::Face) < 100);
}

/// Many more triangles than needed would take a long time to cut and to merge again.
#[test]
fn a_very_thin_strip_has_few_triangles() {
    let mut strip = grid(1);
    for place in strip.positions_mut() {
        place.x *= 100.0;
        place.z *= 0.01;
    }
    let count = even(strip, &to(0.05)).count(Domain::Face);
    assert!((4000..12000).contains(&count), "{count}");
}
