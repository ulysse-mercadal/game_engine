use edit_mesh_types::Domain;
use mesh_testing::{assert_closed, cube, grid, volume};
use modeling_types::{Modifier, Places};
use wireframe_modifier::Wireframe;

/// The bars are 2.2 and 1.8 meters long, and overlap in the corners.
#[test]
fn edges_become_bars() {
    let wireframe = Wireframe {
        thickness: 0.2,
        replaces: true,
    };
    let frame = wireframe.apply(&cube(), &Places::default()).unwrap();
    assert_closed(&frame);
    assert!(
        volume(&frame) > 0.8 && volume(&frame) < 1.2,
        "{}",
        volume(&frame)
    );
    let flat = wireframe.apply(&grid(2), &Places::default()).unwrap();
    assert_closed(&flat);
    assert!((volume(&flat) - 0.2 * (4.0 - 4.0 * 0.64 - 0.0)).abs() < 0.2);
}

#[test]
fn the_faces_can_stay() {
    let wireframe = Wireframe {
        replaces: false,
        ..Wireframe::default()
    };
    let both = wireframe.apply(&cube(), &Places::default()).unwrap();
    assert_eq!(both.count(Domain::Face), 6 + 24 * 3);
}

/// Three faces for each corner are a lot more than what comes in.
#[test]
fn a_frame_that_would_be_too_large_is_refused() {
    let result = Wireframe::default().apply(&grid(600), &Places::default());
    assert!(result.is_err());
}
