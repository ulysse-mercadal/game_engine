use displace_modifier::{Direction, Displace, Pattern};
use edit_mesh_types::{EditMesh, Weight, Weights};
use glam::Vec3;
use mesh_testing::{assert_closed, cube, grid};
use modeling_types::{Modifier, Places};

/// The mesh once the modifier is applied.
///
/// # Arguments
///
/// * `displace` - The settings.
/// * `mesh` - The mesh before.
fn apply(displace: &Displace, mesh: &EditMesh) -> EditMesh {
    displace.apply(mesh, &Places::default()).unwrap()
}

#[test]
fn a_flat_pattern_pushes_the_surface_out() {
    let displace = Displace {
        pattern: Pattern::Flat,
        strength: 2.0,
        ..Displace::default()
    };
    let result = apply(&displace, &grid(3));
    assert!(result.positions().iter().all(|it| it.y == 1.0));
    let cube = apply(&displace, &cube());
    assert_closed(&cube);
    let corners = cube.positions().iter();
    assert!(
        corners
            .map(|it| it.length())
            .all(|it| (it - 3_f32.sqrt() - 1.0).abs() < 1e-5)
    );
}

#[test]
fn an_axis_replaces_the_surface() {
    let displace = Displace {
        pattern: Pattern::Clouds,
        direction: Direction::X,
        size: 2.3,
        ..Displace::default()
    };
    let before = grid(8);
    let result = apply(&displace, &before);
    let moves = result.positions().iter().zip(before.positions());
    let moves: Vec<_> = moves.map(|(after, before)| *after - *before).collect();
    assert!(moves.iter().all(|it| it.y == 0.0 && it.z == 0.0));
    assert!(moves.iter().all(|it| it.x.abs() <= 0.1));
    assert!(moves.iter().any(|it| it.x != moves[0].x));
}

#[test]
fn a_group_says_how_much_each_vertex_moves() {
    let mut mesh = grid(1);
    let weight = |value| vec![Weight { group: 0, value }];
    let vertices = vec![weight(1.0), weight(0.5), Vec::new(), Vec::new()];
    let weights = Weights::new(vec!["top".into()], vertices).unwrap();
    mesh.set_weights(weights).unwrap();
    let displace = Displace {
        pattern: Pattern::Flat,
        middle: 0.0,
        strength: 1.0,
        group: "top".into(),
        ..Displace::default()
    };
    let heights: Vec<_> = apply(&displace, &mesh)
        .positions()
        .iter()
        .map(|it| it.y)
        .collect();
    assert_eq!(heights, [1.0, 0.5, 0.0, 0.0]);
    let missing = Displace {
        group: "gone".into(),
        ..displace
    };
    assert!(
        apply(&missing, &mesh)
            .positions()
            .iter()
            .all(|it| it.y == 1.0)
    );
}

#[test]
fn a_size_of_zero_does_not_break_the_mesh() {
    for pattern in [Pattern::Clouds, Pattern::Cells, Pattern::Rings] {
        let displace = Displace {
            pattern,
            size: 0.0,
            ..Displace::default()
        };
        assert!(
            apply(&displace, &grid(4))
                .positions()
                .iter()
                .all(|it| Vec3::is_finite(*it))
        );
    }
}
