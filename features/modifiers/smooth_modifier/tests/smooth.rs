use mesh_testing::{cube, volume};
use modeling_types::{Modifier, Places};
use smooth_modifier::Smooth;

#[test]
fn more_is_softer() {
    let volume = |factor, repeat| {
        let smooth = Smooth { factor, repeat };
        volume(&smooth.apply(&cube(), &Places::default()).unwrap())
    };
    assert_eq!(volume(0.5, 0), 8.0);
    assert!(volume(0.5, 1) < 8.0);
    assert!(volume(0.5, 3) < volume(0.5, 1));
}
