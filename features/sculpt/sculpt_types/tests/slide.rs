use edit_mesh_types::EditMesh;
use glam::Vec3;
use mesh_testing::grid;
use sculpt_types::{
    DabPlace, Footprint, Paint, PenUse, Reach, SculptBrush, SculptPlane, SculptStroke,
    SculptSurface, SculptSymmetry,
};

/// Takes the faces along, as far as the brush goes.
const SLIDE: SculptBrush = SculptBrush {
    effect: |_, dab| dab.place.motion,
    mark: None,
    reads_groups: false,
    slides: true,
    reach: Reach::Below,
    footprint: Footprint::Ball,
    grip: None,
    cloth: None,
    passes: 1,
    hardness: 1.0,
    smoothing: 0.0,
    is_front_only: false,
    plane: SculptPlane::USUAL,
    own: [0.0; 2],
    reads_start: false,
    builds_up: true,
    paint: Paint::WHITE,
    pen: PenUse {
        strength: false,
        radius: false,
        smoothing: false,
        hardness: false,
    },
    falloff: |_| 1.0,
    strength: 1.0,
    share: 1.0,
    symmetry: SculptSymmetry::NONE,
};

/// Ground of 20 by 20 squares, with its middle at the origin.
///
/// # Arguments
///
/// * `height` - How high it is at a place.
fn ground(height: impl Fn(Vec3) -> f32) -> EditMesh {
    let mut mesh = grid(20);
    let places = mesh.positions_mut().iter_mut();
    let middle = Vec3::new(10.0, 0.0, 10.0);
    places.for_each(|place| {
        let on_ground = Vec3::new(place.x, 0.0, place.z) - middle;
        *place = on_ground.with_y(height(on_ground));
    });
    mesh
}

/// Where the vertices are once a brush went somewhere in many small steps.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `brush` - The brush.
/// * `radius` - Its size.
/// * `way` - Where it starts, and where it ends.
fn stroke(mesh: &EditMesh, brush: SculptBrush, radius: f32, way: [Vec3; 2]) -> Vec<Vec3> {
    const STEPS: usize = 40;
    let [from, to] = way;
    let motion = (to - from) / STEPS as f32;
    let mut surface = SculptSurface::new(mesh);
    let mut stroke = SculptStroke::new(brush);
    for step in 1..=STEPS {
        let place = DabPlace {
            center: from + motion * step as f32,
            radius,
            motion,
            ..DabPlace::default()
        };
        stroke.touch(&mut surface, place);
    }
    surface.mesh().positions().to_vec()
}

#[test]
fn a_vertex_goes_on_across_a_valley() {
    let height = |place: Vec3| place.x.abs() * 3.0;
    let mesh = ground(height);
    let slid = stroke(&mesh, SLIDE, 100.0, [Vec3::ZERO, Vec3::X * 16.0]);
    for (old, new) in mesh.positions().iter().zip(&slid) {
        assert!((new.y - height(*new)).abs() < 1e-3, "{new} is not on it");
        if old.x == -1.0 && old.z.abs() < 10.0 {
            assert!(new.x > 0.0, "{old} stays at {new}");
        }
    }
}

#[test]
fn a_border_keeps_its_shape_however_far_it_slides() {
    let mesh = ground(|_| 0.0);
    let slid = stroke(&mesh, SLIDE, 100.0, [Vec3::ZERO, Vec3::X * 5.0]);
    for (old, new) in mesh.positions().iter().zip(&slid) {
        let is_beside = old.x.abs() == 10.0;
        let expected = match is_beside {
            true => *old,
            false => old.with_x((old.x + 5.0).min(10.0)),
        };
        assert!(new.distance(expected) < 1e-3, "{old} goes to {new}");
    }
}

#[test]
fn the_middle_of_a_mirror_and_a_locked_axis_stay() {
    let mesh = ground(|place| place.x.abs() * -2.0);
    let way = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(4.0, 0.0, 3.0)];
    let mirrored = SculptBrush {
        symmetry: SculptSymmetry {
            mirror: [true, false, false],
            ..SculptSymmetry::NONE
        },
        ..SLIDE
    };
    let slid = stroke(&mesh, mirrored, 3.0, way);
    let is_moved = |(old, new): (&Vec3, &Vec3)| old.x == 0.0 && old.z != new.z;
    assert!(mesh.positions().iter().zip(&slid).any(is_moved));
    for (old, new) in mesh.positions().iter().zip(&slid) {
        assert!(old.x != 0.0 || (new.x == 0.0 && new.y == 0.0), "{new}");
        let other = Vec3::new(-new.x, new.y, new.z);
        let has_other = slid.iter().any(|it| it.distance(other) < 1e-3);
        assert!(has_other, "nothing is on the other side of {new}");
    }
    let locked = SculptBrush {
        symmetry: SculptSymmetry {
            locked: [false, false, true],
            ..SculptSymmetry::NONE
        },
        ..SLIDE
    };
    let slid = stroke(&mesh, locked, 3.0, way);
    let mut both = mesh.positions().iter().zip(&slid);
    assert!(both.all(|(old, new)| old.z == new.z));
}
