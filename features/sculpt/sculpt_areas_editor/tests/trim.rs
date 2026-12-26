use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Affine3A, Quat, Vec2, Vec3};
use mesh_testing::{assert_closed, ball, cube, grid, volume};
use sculpt_areas_editor::tools;
use sculpt_types::{
    Area, AreaInput, AreaStart, Outline, SculptCamera, SculptEdit, SculptInput, SculptSymmetry,
};

/// What the user does.
#[derive(Clone)]
struct Cut {
    outline: Outline,
    /// The number of the choice of each option.
    options: [usize; 4],
    is_opposite: bool,
    is_outside: bool,
    is_flat: bool,
    start: Option<AreaStart>,
    symmetry: SculptSymmetry,
}

impl Cut {
    /// Removes what is behind an outline, seen without perspective.
    ///
    /// # Arguments
    ///
    /// * `outline` - The outline.
    fn new(outline: Outline) -> Self {
        Self {
            outline,
            options: [0; 4],
            is_opposite: false,
            is_outside: false,
            is_flat: true,
            start: None,
            symmetry: SculptSymmetry::NONE,
        }
    }

    /// What it makes of a mesh, seen from 5 meters away along Z.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn of(&self, mesh: &EditMesh) -> Result<EditMesh, &'static str> {
        let mut tools = tools();
        let tool = tools.find(|tool| tool.id == "sculpt.area_trim").unwrap();
        let camera = SculptCamera {
            to_eye: Affine3A::from_translation(Vec3::NEG_Z * 5.0),
            is_flat: self.is_flat,
        };
        let mut area = Area::new(self.outline.clone(), camera, &self.symmetry);
        area.is_outside = self.is_outside;
        let [vertices, faces] = [Domain::Vertex, Domain::Face].map(|domain| mesh.count(domain));
        let edit = (tool.change)(&AreaInput {
            sculpture: SculptInput {
                mesh,
                topology: &Topology::new(mesh),
                mask: &vec![0.0; vertices],
                groups: &vec![0; faces],
                hidden: &vec![false; faces],
                face: None,
                seed: 0,
                thickness: 0.0,
                color: glam::Vec4::ZERO,
                tolerance: 0.0,
            },
            area: &area,
            is_opposite: self.is_opposite,
            start: self.start,
            options: &self.options,
        })?;
        match edit {
            SculptEdit::Mesh(mesh) => Ok(*mesh),
            _ => panic!("the mesh is not replaced"),
        }
    }
}

/// A box on the screen.
///
/// # Arguments
///
/// * `low` - Its lowest corner.
/// * `high` - Its highest one.
fn rectangle(low: [f32; 2], high: [f32; 2]) -> Outline {
    let corners = [low, [high[0], low[1]], high, [low[0], high[1]]];
    Outline::Loop(corners.map(Vec2::from).to_vec())
}

/// Checks the volume of what a cut makes of a cube, as a part of the whole cube.
///
/// # Arguments
///
/// * `cut` - The cut.
/// * `expected` - The volume.
#[track_caller]
fn assert_left(cut: &Cut, expected: f32) {
    let cube = cube();
    let left = cut.of(&cube).unwrap();
    assert_closed(&left);
    let share = volume(&left) / volume(&cube);
    assert!((share - expected).abs() < 1e-3, "{share}, {expected}");
}

/// Half of the side of the cube.
fn half() -> f32 {
    cube().position(0).abs().max_element()
}

#[test]
fn the_volume_of_an_area_is_removed_or_kept_alone() {
    let half = half();
    let mut cut = Cut::new(rectangle([half / 2.0, -9.0], [9.0, 9.0]));
    assert_left(&cut, 0.75);
    cut.symmetry.mirror[0] = true;
    assert_left(&cut, 0.5);
    cut.is_outside = true;
    assert_left(&cut, 0.5);
    cut.symmetry = SculptSymmetry::NONE;
    assert_left(&cut, 0.25);
}

#[test]
fn a_volume_is_added_as_deep_as_the_mesh() {
    let half = half();
    let mut cut = Cut::new(rectangle([0.0, -half], [half * 2.0, half]));
    cut.options[0] = 1;
    let added = cut.of(&cube()).unwrap();
    assert_closed(&added);
    let share = volume(&added) / volume(&cube());
    assert!((1.5..1.55).contains(&share), "{share}");
    cut.options[0] = 0;
    cut.is_opposite = true;
    let same = cut.of(&cube()).unwrap();
    assert!((volume(&same) - volume(&added)).abs() < 1e-4);
    cut.options[0] = 2;
    assert!(volume(&cut.of(&cube()).unwrap()) < volume(&cube()));
    cut.is_opposite = false;
    let joined = cut.of(&cube()).unwrap();
    assert_eq!(joined.count(Domain::Face), 12);
    cut.is_outside = true;
    assert!(cut.of(&cube()).is_err());
}

#[test]
fn a_line_cuts_all_that_is_on_its_right() {
    for is_flat in [true, false] {
        let line = Outline::Line {
            ends: [Vec2::new(0.0, 0.01), Vec2::new(0.0, 0.02)],
            is_limited: false,
        };
        let mut cut = Cut::new(line);
        cut.is_flat = is_flat;
        assert_left(&cut, 0.5);
    }
}

#[test]
fn a_cut_gets_wider_with_the_distance_unless_it_is_straight() {
    let outline = rectangle([-0.05, -0.05], [0.05, 0.05]);
    let mut cut = Cut::new(outline);
    cut.is_flat = false;
    let widths = |cut: &Cut| {
        let half = half();
        let left = cut.of(&cube()).unwrap();
        [half, -half].map(|z| {
            let places = left.positions().iter();
            let there = places.filter(|it| (it.z - z).abs() < 1e-3 && it.x.abs() < half * 0.9);
            there.map(|it| it.x.abs()).fold(0.0, f32::max)
        })
    };
    let [near, far] = widths(&cut);
    assert!(near > 0.0 && far > near * 1.05, "{near}, {far}");
    cut.options[2] = 1;
    let [near, far] = widths(&cut);
    assert!((near - far).abs() < 1e-3 && near > 0.0, "{near}, {far}");
}

#[test]
fn a_cut_can_stop_around_its_start_and_follow_the_surface() {
    let half = half();
    let mut cut = Cut::new(rectangle([-9.0, -9.0], [9.0, 9.0]));
    cut.start = Some(AreaStart {
        place: Vec3::Z * half,
        normal: Vec3::Z,
        reach: half / 2.0,
    });
    cut.options[3] = 1;
    assert_left(&cut, 0.75);
    let turned = Quat::from_rotation_y(0.5) * Vec3::Z;
    cut.start = Some(AreaStart {
        place: Vec3::ZERO,
        normal: turned,
        reach: half * 9.0,
    });
    cut.options[1] = 1;
    cut.outline = rectangle([-9.0, 0.0], [9.0, 9.0]);
    assert_left(&cut, 0.5);
    cut.start = Some(AreaStart {
        normal: Vec3::X,
        ..AreaStart::default()
    });
    assert!(cut.of(&cube()).is_err());
}

#[test]
fn the_new_faces_are_in_a_group() {
    let cut = Cut::new(rectangle([0.0, -9.0], [9.0, 9.0]));
    let left = cut.of(&ball(16)).unwrap();
    let groups = left.values::<i32>(Domain::Face, names::GROUP).unwrap();
    for (face, group) in (0..).zip(groups) {
        let is_new = left.face_normal(face).x > 0.99;
        assert_eq!(*group, i32::from(is_new));
    }
    assert!(groups.contains(&1));
}

#[test]
fn a_mesh_with_a_hole_is_not_cut() {
    let cut = Cut::new(rectangle([0.0, -9.0], [9.0, 9.0]));
    assert!(cut.of(&grid(4)).is_err());
}

#[test]
fn a_joined_volume_looks_outward_however_it_is_drawn() {
    let half = half();
    let Outline::Loop(corners) = rectangle([half * 2.0, 0.0], [half * 3.0, half]) else {
        unreachable!()
    };
    let turned = corners.iter().rev().copied().collect();
    let line = Outline::Line {
        ends: [Vec2::new(half * 2.0, 0.0), Vec2::new(half * 2.0, half)],
        is_limited: true,
    };
    for outline in [Outline::Loop(corners), Outline::Loop(turned), line] {
        let mut cut = Cut::new(outline);
        cut.options[0] = 2;
        let joined = cut.of(&cube()).unwrap();
        assert!(volume(&joined) > volume(&cube()) * 1.1);
    }
}

#[test]
fn what_an_outline_goes_around_twice_stays() {
    let half = half();
    let scaled = |points: &[[f32; 2]]| {
        let points = points.iter().map(|point| Vec2::from(*point) * half);
        Outline::Loop(points.collect())
    };
    let eight = scaled(&[[-0.5, -0.5], [0.5, 0.5], [0.5, -0.5], [-0.5, 0.5]]);
    assert_left(&Cut::new(eight), 1.0 - 0.125);
    let ring = scaled(&[
        [-0.5, -0.5],
        [0.5, -0.5],
        [0.5, 0.5],
        [-0.4, 0.5],
        [-0.4, -0.4],
        [0.4, -0.4],
        [0.4, 0.4],
        [-0.5, 0.4],
    ]);
    assert_left(&Cut::new(ring), 1.0 - (0.99 - 0.64) / 4.0);
}

#[test]
fn a_cut_changes_something_and_leaves_something() {
    let half = half();
    let mut beside = Cut::new(rectangle([half * 2.0, 0.0], [half * 3.0, half]));
    assert!(beside.of(&cube()).is_err());
    beside.is_outside = true;
    assert!(beside.of(&cube()).is_err());
    let mut whole = Cut::new(rectangle([-9.0, -9.0], [9.0, 9.0]));
    assert!(whole.of(&cube()).is_err());
    whole.is_outside = true;
    assert!(whole.of(&cube()).is_err());
    let empty = EditMesh::new(Vec::new(), &[], &[]).unwrap();
    assert!(whole.of(&empty).is_err());
}

#[test]
fn what_is_out_of_an_outline_is_only_removed_around_the_start() {
    let half = half();
    let mut cut = Cut::new(rectangle([-half / 2.0; 2], [half / 2.0; 2]));
    cut.is_outside = true;
    cut.options[3] = 1;
    assert!(cut.of(&cube()).is_err());
    cut.start = Some(AreaStart {
        place: Vec3::Z * half,
        normal: Vec3::Z,
        reach: half,
    });
    assert_left(&cut, 0.625);
}

#[test]
fn a_line_is_laid_on_a_surface_that_leans() {
    let line = Outline::Line {
        ends: [Vec2::new(-0.01, 0.0), Vec2::new(0.01, 0.0)],
        is_limited: false,
    };
    for is_flat in [true, false] {
        for lean in [-1.2, 0.0, 1.2] {
            let mut cut = Cut::new(line.clone());
            cut.is_flat = is_flat;
            cut.options[1] = 1;
            cut.start = Some(AreaStart {
                place: Vec3::ZERO,
                normal: Quat::from_rotation_y(lean) * Vec3::Z,
                reach: 0.0,
            });
            assert_left(&cut, 0.5);
        }
    }
}

#[test]
fn the_border_of_a_cut_is_protected_like_the_surface() {
    let mut mesh = cube();
    mesh.values_mut::<f32>(Domain::Vertex, names::MASK)
        .fill(1.0);
    let left = Cut::new(rectangle([0.0, -9.0], [9.0, 9.0]))
        .of(&mesh)
        .unwrap();
    let mask = left.values::<f32>(Domain::Vertex, names::MASK).unwrap();
    assert!(mask.iter().all(|mask| (mask - 1.0).abs() < 1e-4));
}

#[test]
fn vertices_without_a_face_are_kept() {
    let mut places = cube().positions().to_vec();
    places.push(Vec3::X * 7.0);
    let faces: Vec<Vec<u32>> = cube()
        .faces()
        .map(|face| face.vertices().collect())
        .collect();
    let mesh = EditMesh::new(places, &faces, &[]).unwrap();
    let cut = Cut::new(rectangle([0.0, -9.0], [9.0, 9.0]));
    let left = cut.of(&mesh).unwrap();
    assert!(left.positions().contains(&(Vec3::X * 7.0)));
}
