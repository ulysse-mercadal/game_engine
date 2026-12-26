use edit_mesh_types::EditMesh;
use glam::Vec3;
use mesh_testing::{ball, mesh};
use modeling_types::{Modifier, Places};
use wave_modifier::{Shape, Wave};

/// How high a wave is at some distances of the center, on a flat line.
///
/// # Arguments
///
/// * `wave` - The settings.
/// * `distances` - Where to look.
fn heights(wave: &Wave, distances: &[f32]) -> Vec<f32> {
    let points: Vec<_> = distances.iter().map(|x| [*x, 0.0, 0.0]).collect();
    let after = wave.apply(&mesh(&points, &[], &[]), &Places::default());
    after.unwrap().positions().iter().map(|it| it.y).collect()
}

#[test]
fn waves_run_away_from_the_center() {
    let wave = Wave {
        height: 2.0,
        length: 1.0,
        speed: 1.0,
        moment: 1.5,
        ..Wave::default()
    };
    let [near, top, end, still] = heights(&wave, &[0.5, 1.0, 1.5, 3.0])[..] else {
        panic!("a vertex is gone");
    };
    assert_eq!([near, top, still], [0.0, 2.0, 0.0]);
    assert!(end.abs() < 1e-6);
    let later = Wave {
        moment: 2.0,
        ..wave
    };
    assert_eq!(heights(&later, &[1.5, -1.5]), [2.0, 2.0]);
}

#[test]
fn the_last_wave_leaves_the_center_flat() {
    let wave = Wave {
        length: 1.0,
        moment: 3.25,
        ends_at: Some(1.0),
        ..Wave::default()
    };
    let [center, passed, top] = heights(&wave, &[0.0, 1.75, 2.75])[..] else {
        panic!("a vertex is gone");
    };
    assert_eq!([center, passed], [0.0; 2]);
    assert!((top - 0.1).abs() < 1e-6);
}

#[test]
fn the_axis_and_the_normals_are_followed() {
    let along_z = Wave {
        shape: Shape::Z,
        length: 1.0,
        moment: 1.5,
        ..Wave::default()
    };
    assert_eq!(heights(&along_z, &[0.0, 0.3, 2.0]), [0.1; 3]);
    let out = Wave {
        follows_normals: true,
        ..along_z
    };
    let before: EditMesh = ball(8);
    let after = out.apply(&before, &Places::default()).unwrap();
    let pairs = before.positions().iter().zip(after.positions());
    for (old, new) in pairs.filter(|(old, new)| old != new) {
        assert!((*new - *old).cross(*old).length() < 0.05, "{old} {new}");
    }
    assert_ne!(after, before);
    assert!(after.positions().iter().all(|it| it.length() < 1.0 + 0.11));
    assert!(
        after
            .positions()
            .iter()
            .any(|it| it.distance(Vec3::ZERO) > 1.01)
    );
}
