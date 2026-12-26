//! Edges and vertices that slide on a surface, and other ways to move and extrude.

use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, names};
use glam::{Mat3, Vec2, Vec3};
use mesh_operations::*;
use mesh_testing::{all, assert_closed, ball, counts, cube, grid, select, volume};
use mesh_tools_types::Selection;
use modeling_types::{Gesture, Operation};

/// The line of a grid of four squares where x is 2, from one side to the other.
fn line() -> EditMesh {
    let mesh = grid(4);
    let is_on_it = |vertex: u32| mesh.position(vertex).x == 2.0;
    select(mesh.clone(), Domain::Edge, |edge| {
        mesh.edges()[edge as usize].into_iter().all(is_on_it)
    })
}

/// The places of the selected vertices along X, without those that are there twice.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn along_x(mesh: &EditMesh) -> Vec<i32> {
    let selection = Selection::of(mesh);
    let vertices = selection.elements(Domain::Vertex);
    let places = vertices.map(|it| (mesh.position(it).x * 1000.0).round() as i32);
    let mut places: Vec<_> = places.collect();
    places.sort_unstable();
    places.dedup();
    places
}

/// Checks that the texture did not move on a grid.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn assert_same_texture(mesh: &EditMesh) {
    let uv = mesh.values::<Vec2>(Domain::Corner, names::UV).unwrap();
    for (corner, uv) in (0..).zip(uv) {
        let place = mesh.position(mesh.corner_vertex(corner));
        assert!(uv.distance(Vec2::new(place.x, place.z)) < 1e-5);
    }
}

#[test]
fn edges_slide_to_the_next_ones() {
    let slide = |slide: f32| {
        let slide = SlideEdges {
            slide,
            ..SlideEdges::default()
        };
        slide.apply(&line()).unwrap()
    };
    let half = slide(0.5);
    let side = along_x(&half)[0];
    assert!([1500, 2500].contains(&side));
    assert_same_texture(&half);
    assert_eq!(along_x(&slide(-0.5)), [4000 - side]);
    assert_eq!(along_x(&slide(-9.0)), [2000 + 2 * (2000 - side)]);
    assert_eq!(slide(0.0), line());
}

#[test]
fn edges_follow_the_mouse() {
    for moved in [Vec3::X * 0.25, Vec3::X * -0.25] {
        let gesture = Gesture {
            moved,
            ..Gesture::default()
        };
        let slide = SlideEdges::default().follow(&line(), &gesture);
        let moved = 2000 + (moved.x * 1000.0) as i32;
        assert_eq!(along_x(&slide.apply(&line()).unwrap()), [moved]);
    }
}

/// The line takes the shape of the one beside it.
#[test]
fn even_edges_stay_as_far_from_one_side() {
    let mut mesh = line();
    let bent = (0..25).find(|vertex| mesh.position(*vertex) == Vec3::new(1.0, 0.0, 2.0));
    mesh.positions_mut()[bent.unwrap() as usize].x = 0.5;
    let distances = |is_flipped| {
        let slide = SlideEdges {
            slide: 0.2,
            is_even: true,
            is_flipped,
        };
        along_x(&slide.apply(&mesh).unwrap()).len()
    };
    let mut found = [distances(false), distances(true)];
    found.sort_unstable();
    assert_eq!(found, [1, 2]);
}

/// Two sides of a square are selected: the corner between them goes inside of it.
#[test]
fn a_corner_slides_inside_of_its_face() {
    let mesh = grid(1);
    let is_kept = |edge: u32| mesh.edges()[edge as usize].contains(&0);
    let corner = select(mesh.clone(), Domain::Edge, is_kept);
    let slid = [0.5, -0.5].map(|slide| {
        let slide = SlideEdges {
            slide,
            ..SlideEdges::default()
        };
        slide.apply(&corner).unwrap().position(0)
    });
    assert!(slid.contains(&Vec3::new(0.5, 0.0, 0.5)));
}

#[test]
fn what_cannot_slide_says_why() {
    let slide = SlideEdges::default();
    assert!(slide.apply(&all(grid(2))).is_err());
    assert!(slide.apply(&grid(2)).is_err());
    assert!(SlideVertices::default().apply(&grid(2)).is_err());
    let one = select(line(), Domain::Vertex, |vertex| vertex == 3);
    assert!(slide.apply(&one).is_err());
    let lost = SlideEdges {
        slide: f32::NAN,
        ..slide
    };
    assert!(lost.apply(&line()).is_err());
}

#[test]
fn vertices_slide_on_the_edge_that_is_chosen() {
    let mesh = select(grid(2), Domain::Vertex, |vertex| vertex == 4);
    let slide = SlideVertices {
        slide: 0.25,
        direction: Vec3::new(1.0, 0.0, 0.3),
        stays_on_edge: true,
    };
    let slid = slide.apply(&mesh).unwrap();
    assert_eq!(slid.position(4), Vec3::new(1.25, 0.0, 1.0));
    assert_same_texture(&slid);
    let far = SlideVertices {
        slide: 3.0,
        ..slide.clone()
    };
    assert_eq!(far.apply(&mesh).unwrap().position(4).x, 2.0);
    let past = SlideVertices {
        stays_on_edge: false,
        ..far
    };
    assert_eq!(past.apply(&mesh).unwrap().position(4).x, 4.0);
    let gesture = Gesture {
        start: mesh.position(4),
        moved: Vec3::X * 2.5,
        ..Gesture::default()
    };
    assert_eq!(slide.follow(&mesh, &gesture).slide, 1.0);
    assert!((past.follow(&mesh, &gesture).slide - 2.5).abs() < 1e-5);
}

#[test]
fn a_shear_leans_the_sides() {
    let shear = Shear {
        angle: 45_f32.to_radians(),
        ..Shear::default()
    };
    let leaning = shear.apply(&all(cube())).unwrap();
    assert!((volume(&leaning) - 8.0).abs() < 1e-3);
    for (old, new) in cube().positions().iter().zip(leaning.positions()) {
        assert!(new.distance(*old + Vec3::X * old.y) < 1e-5);
    }
    let gesture = Gesture {
        moved: Vec3::X,
        ..Gesture::default()
    };
    let followed = Shear::default().follow(&all(cube()), &gesture);
    assert!((followed.angle - shear.angle).abs() < 1e-5);
    let from_side = Shear {
        view: Mat3::from_rotation_y(std::f32::consts::FRAC_PI_2),
        ..shear
    };
    let leaning = from_side.apply(&all(cube())).unwrap();
    let place = leaning.position(7);
    assert!(place.distance(Vec3::new(1.0, 1.0, 0.0)) < 1e-5, "{place}");
}

#[test]
fn a_box_becomes_a_ball() {
    let mut mesh = all(cube());
    mesh.positions_mut()[7] *= 2.0;
    let round = ToSphere {
        center: Some(Vec3::ZERO),
        ..ToSphere::default()
    };
    let radius = 3_f32.sqrt() * 9.0 / 8.0;
    for place in round.apply(&mesh).unwrap().positions() {
        assert!((place.length() - radius).abs() < 1e-4);
    }
    let push = PushPull {
        distance: 1.0,
        ..PushPull::default()
    };
    for place in push.apply(&all(cube())).unwrap().positions() {
        assert!((place.length() - 3_f32.sqrt() - 1.0).abs() < 1e-4);
    }
}

#[test]
fn a_random_movement_is_always_the_same() {
    let mesh = all(grid(5));
    let random = Randomize::default();
    let once = random.apply(&mesh).unwrap();
    assert_eq!(once, random.apply(&mesh).unwrap());
    let far = |mesh: &EditMesh| {
        let places = mesh.positions().iter().zip(grid(5).positions().to_vec());
        let far = places.map(|(new, old)| new.distance(old));
        far.collect::<Vec<_>>()
    };
    assert!(far(&once).iter().all(|it| (0.0..=0.1001).contains(it)));
    let other = Randomize { seed: 1, ..random };
    assert_ne!(once, other.apply(&mesh).unwrap());
    let up = Randomize {
        evenness: 1.0,
        along_normals: 1.0,
        ..other
    };
    for place in up.apply(&mesh).unwrap().positions() {
        assert!((place.y - 0.1).abs() < 1e-5);
    }
}

#[test]
fn both_sides_of_a_line_are_cut() {
    let mesh = OffsetLoops::default().apply(&line()).unwrap();
    assert_eq!(along_x(&mesh), [1500, 2500]);
    assert_eq!(counts(&mesh)[2], 16 + 8);
    assert_same_texture(&mesh);
}

/// Without room for a whole face, the ends are only cut if the user wants it.
#[test]
fn a_cut_goes_around_the_ends() {
    let mesh = grid(4);
    let inside = [Vec3::new(2.0, 0.0, 1.0), Vec3::new(2.0, 0.0, 2.0)];
    let one = select(mesh.clone(), Domain::Edge, |edge| {
        let ends = mesh.edges()[edge as usize].map(|end| mesh.position(end));
        ends.into_iter().all(|end| inside.contains(&end))
    });
    let open = OffsetLoops::default().apply(&one).unwrap();
    assert_eq!(Selection::of(&open).elements(Domain::Edge).count(), 2);
    let around = OffsetLoops {
        goes_around: true,
        ..OffsetLoops::default()
    };
    let around = around.apply(&one).unwrap();
    assert_eq!(Selection::of(&around).elements(Domain::Edge).count(), 6);
}

/// The top of a cube goes up or down without new faces, and a part of it leaves an even wall.
#[test]
fn a_box_gets_longer() {
    let top = |mesh: &EditMesh| {
        let faces = 0..mesh.count(Domain::Face) as u32;
        faces.max_by(|a, b| mesh.face_center(*a).y.total_cmp(&mesh.face_center(*b).y))
    };
    let mesh = select(cube(), Domain::Face, |face| Some(face) == top(&cube()));
    for (height, expected) in [(1.0, 12.0), (-1.0, 4.0)] {
        let extrude = ExtrudeManifold {
            offset: Vec3::Y * height,
        };
        let result = extrude.apply(&mesh).unwrap();
        assert_eq!(counts(&result), [8, 12, 6]);
        assert!((volume(&result) - expected).abs() < 1e-4);
        assert_closed(&result);
    }
    let cut = LoopCut::default().apply(&cube()).unwrap();
    let centers = |face: u32| cut.face_center(face);
    let highest = (0..cut.count(Domain::Face) as u32)
        .map(|face| centers(face).to_array().into_iter().fold(0.0, f32::max));
    let highest = highest.fold(0.0, f32::max);
    let half = (0..cut.count(Domain::Face) as u32).find(|face| {
        let center = centers(*face);
        center.max_element() == highest && cut.face_normal(*face).max_element() > 0.9
    });
    let half = half.unwrap();
    let down = ExtrudeManifold {
        offset: -cut.face_normal(half),
    };
    let step = down.apply(&select(cut.clone(), Domain::Face, |face| face == half));
    let step = step.unwrap();
    assert_closed(&step);
    assert!(volume(&step) < 7.9);
}

#[test]
fn a_shape_gets_thicker_along_its_normals() {
    let extrude = ExtrudeAlongNormals {
        distance: 1.0,
        is_even: true,
    };
    let corner = select(cube(), Domain::Face, |face| {
        cube().face_normal(face).min_element() > -0.5
    });
    let thick = extrude.apply(&corner).unwrap();
    assert_closed(&thick);
    let far = thick.positions().iter().copied().reduce(Vec3::max).unwrap();
    assert!(far.distance(Vec3::splat(2.0)) < 1e-4, "{far}");
    assert!(extrude.apply(&line()).is_err());
}

#[test]
fn a_selection_is_extruded_to_a_point() {
    let to = ExtrudeTo {
        point: Vec3::new(3.0, 0.0, 0.0),
        turns: true,
    };
    let alone = to.apply(&grid(1)).unwrap();
    assert_eq!(counts(&alone)[0], 5);
    assert_eq!(along_x(&alone), [3000]);
    let up = select(cube(), Domain::Face, |face| {
        cube().face_normal(face).y > 0.9
    });
    let tube = to.apply(&up).unwrap();
    assert_closed(&tube);
    let selection = Selection::of(&tube);
    assert!(selection.center(&tube).distance(to.point) < 1e-4);
    let way = to.point - Vec3::Y;
    assert!(selection.normal(&tube).distance(way.normalize()) < 1e-3);
    let alone = to.apply(&select(grid(1), Domain::Vertex, |vertex| vertex == 0));
    assert_eq!(counts(&alone.unwrap()), [5, 5, 1]);
    assert_closed(&ToSphere::default().apply(&all(ball(4))).unwrap());
}

/// The square in the middle of a grid of four squares, whose sides are selected.
fn ring() -> EditMesh {
    let mesh = grid(4);
    let is_inside = |vertex: u32| {
        let place = mesh.position(vertex) - Vec3::new(2.0, 0.0, 2.0);
        place.abs().max_element() == 1.0
    };
    select(mesh.clone(), Domain::Edge, |edge| {
        let ends = mesh.edges()[edge as usize];
        let middle = (mesh.position(ends[0]) + mesh.position(ends[1])) / 2.0;
        let is_side = (middle - Vec3::new(2.0, 0.0, 2.0)).abs().max_element() == 1.0;
        is_side && ends.into_iter().all(is_inside)
    })
}

/// The mouse holds the edge that is the closest to it.
#[test]
fn a_closed_line_follows_the_mouse() {
    let slide = |start: Vec3, moved: Vec3| {
        let gesture = Gesture {
            start,
            moved,
            view: Vec3::Y,
            ..Gesture::default()
        };
        SlideEdges::default().follow(&ring(), &gesture).slide
    };
    let right = slide(Vec3::new(3.1, 0.0, 2.0), Vec3::X * 0.4);
    assert!((right.abs() - 0.4).abs() < 1e-4, "{right}");
    assert_eq!(slide(Vec3::new(3.1, 0.0, 2.0), Vec3::X * -0.4), -right);
    assert_eq!(slide(Vec3::new(0.9, 0.0, 2.0), Vec3::X * -0.4), right);
}

/// The view is at 60° from the edge, and the mouse is at its end.
#[test]
fn an_edge_that_goes_away_follows_the_mouse() {
    let view = Vec3::new(60_f32.to_radians().sin(), 60_f32.to_radians().cos(), 0.0);
    let gesture = Gesture {
        start: Vec3::new(2.0, 0.0, 2.0),
        moved: Vec3::X.reject_from_normalized(view),
        view,
        ..Gesture::default()
    };
    let slide = SlideEdges::default().follow(&line(), &gesture).slide;
    assert!((slide.abs() - 1.0).abs() < 1e-4, "{slide}");
}

/// A face with a hollow corner at (1, 1), and a vertex in the middle of the side at the left.
fn hollow() -> EditMesh {
    let ring = [[0, 0], [0, 1], [0, 2], [1, 2], [1, 1], [2, 1], [2, 0]];
    let nothing = EditMesh::default();
    let mut builder = MeshBuilder::new(&nothing);
    let vertices = ring.map(|[x, z]| {
        let place = Vec3::new(x as f32, 0.0, z as f32);
        builder.vertex(place, Mix::nothing())
    });
    builder.face(vertices.map(|it| (it, Mix::nothing())), Mix::nothing());
    builder.finish()
}

#[test]
fn hollow_and_straight_corners_slide_inside_of_the_face() {
    let mesh = hollow();
    let with = |vertex: u32| {
        select(mesh.clone(), Domain::Edge, |edge| {
            mesh.edges()[edge as usize].contains(&vertex)
        })
    };
    let slid = |mesh: &EditMesh, vertex: u32| {
        let slides = [0.5, -0.5].map(|slide| {
            let slide = SlideEdges {
                slide,
                ..SlideEdges::default()
            };
            slide.apply(mesh).unwrap().position(vertex)
        });
        let moved = slides.into_iter().find(|it| *it != mesh.position(vertex));
        moved.unwrap()
    };
    let corner = slid(&with(4), 4);
    assert!(corner.distance(Vec3::new(0.5, 0.0, 0.5)) < 1e-4, "{corner}");
    let straight = slid(&with(1), 1);
    assert!(
        straight.distance(Vec3::new(0.5, 0.0, 1.0)) < 1e-4,
        "{straight}"
    );
    let cut = OffsetLoops::default().apply(&with(4)).unwrap();
    let area = |mesh: &EditMesh| -> f32 {
        let faces = 0..mesh.count(Domain::Face) as u32;
        faces
            .map(|face| mesh.face_area_normal(face).length() / 2.0)
            .sum()
    };
    assert!((area(&cut) - 3.0).abs() < 1e-4);
}

/// Corners and vertices between two edges keep their texture in place too.
#[test]
fn the_texture_stays_in_place_everywhere() {
    let triangles = Triangulate.apply(&all(grid(4))).unwrap();
    let is_on_it = |vertex: u32| triangles.position(vertex).x == 2.0;
    let of_triangles = select(triangles.clone(), Domain::Edge, |edge| {
        triangles.edges()[edge as usize].into_iter().all(is_on_it)
    });
    let one = grid(1);
    let corner = select(one.clone(), Domain::Edge, |edge| {
        one.edges()[edge as usize].contains(&0)
    });
    for mesh in [of_triangles, corner, ring()] {
        for slide in [0.5, -0.5] {
            let slide = SlideEdges {
                slide,
                ..SlideEdges::default()
            };
            assert_same_texture(&slide.apply(&mesh).unwrap());
        }
    }
}

/// An object that is four times as high leans as much as another one on the screen.
#[test]
fn a_shear_follows_the_shape_of_the_object() {
    let object = Mat3::from_diagonal(Vec3::new(1.0, 4.0, 1.0)) * Mat3::from_rotation_z(0.4);
    let shear = Shear {
        angle: 45_f32.to_radians(),
        view: object.inverse(),
        ..Shear::default()
    };
    let leaning = shear.apply(&all(cube())).unwrap();
    for (old, new) in cube().positions().iter().zip(leaning.positions()) {
        let [old, new] = [*old, *new].map(|place| object * place);
        assert!(new.distance(old + Vec3::X * old.y) < 1e-4);
    }
}

#[test]
fn an_extrusion_leaves_the_rest_as_it_is() {
    let cube = cube();
    let is_top = |vertex: u32| cube.position(vertex).y == 1.0;
    let mut builder = MeshBuilder::new(&cube);
    builder.copy_all(|place| place);
    let ring = [[5, 0], [5, 1], [5, 2], [6, 2], [6, 0]].map(|[x, z]| {
        let place = Vec3::new(x as f32, 0.0, z as f32);
        (builder.vertex(place, Mix::nothing()), Mix::nothing())
    });
    builder.face(ring, Mix::nothing());
    let mesh = select(builder.finish(), Domain::Vertex, |it| it < 8 && is_top(it));
    let higher = ExtrudeManifold { offset: Vec3::Y };
    assert_eq!(counts(&higher.apply(&mesh).unwrap()), counts(&mesh));
    let bottom = |edge: u32| cube.edges()[edge as usize].iter().all(|it| !is_top(*it));
    let first = (0..12).find(|edge| bottom(*edge)).unwrap();
    let ends = cube.edges()[first as usize];
    let mut selection = Selection::of(&mesh);
    selection.edges[first as usize] = true;
    ends.iter()
        .for_each(|end| selection.vertices[*end as usize] = true);
    let mut mesh = mesh;
    selection.write(&mut mesh);
    let extrude = |distance| ExtrudeAlongNormals {
        distance,
        is_even: false,
    };
    assert_eq!(counts(&extrude(1.0).apply(&mesh).unwrap())[2], 11);
    assert!(extrude(f32::NAN).apply(&mesh).is_err());
    let lost = ExtrudeManifold { offset: Vec3::NAN };
    assert!(lost.apply(&mesh).is_err());
}
