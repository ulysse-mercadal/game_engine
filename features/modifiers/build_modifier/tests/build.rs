use build_modifier::Build;
use edit_mesh_types::EditMesh;
use mesh_testing::{counts, grid, mesh};
use modeling_types::{Modifier, Places};

/// What is there at some point.
///
/// # Arguments
///
/// * `build` - The settings, without the moment.
/// * `moment` - The time, in seconds.
/// * `mesh` - The mesh before.
fn shown(build: &Build, moment: f32, mesh: &EditMesh) -> EditMesh {
    let build = Build {
        moment,
        ..build.clone()
    };
    build.apply(mesh, &Places::default()).unwrap()
}

#[test]
fn faces_appear_one_after_the_other() {
    let build = Build {
        starts_at: 1.0,
        duration: 2.0,
        ..Build::default()
    };
    let sheet = grid(2);
    let faces = |build: &Build, moment| counts(&shown(build, moment, &sheet))[2];
    let moments = [0.0, 1.5, 2.0, 3.0, 9.0];
    assert_eq!(moments.map(|moment| faces(&build, moment)), [0, 1, 2, 4, 4]);
    assert_eq!(counts(&shown(&build, 1.5, &sheet)), [4, 4, 1]);
    assert_eq!(shown(&build, 9.0, &sheet), sheet);
    let away = Build {
        is_reversed: true,
        ..build.clone()
    };
    assert_eq!(moments.map(|moment| faces(&away, moment)), [4, 3, 2, 0, 0]);
    let sudden = Build {
        duration: 0.0,
        ..build
    };
    assert_eq!([0.9, 1.0].map(|moment| faces(&sudden, moment)), [0, 4]);
}

#[test]
fn a_seed_always_gives_the_same_order() {
    let half = |seed| {
        let build = Build {
            is_random: true,
            seed,
            ..Build::default()
        };
        shown(&build, 1.0, &grid(6))
    };
    assert_eq!(half(1), half(1));
    assert_ne!(half(1), half(2));
    assert_eq!(counts(&half(2))[2], 18);
}

#[test]
fn a_line_appears_too() {
    let points = [[0.0; 3], [1.0; 3], [2.0; 3]];
    let line = mesh(&points, &[], &[[0, 1], [1, 2]]);
    let build = Build::default();
    assert_eq!(counts(&shown(&build, 1.0, &line)), [2, 1, 0]);
    let dots = mesh(&points, &[], &[]);
    assert_eq!(counts(&shown(&build, 1.0, &dots)), [2, 0, 0]);
}
