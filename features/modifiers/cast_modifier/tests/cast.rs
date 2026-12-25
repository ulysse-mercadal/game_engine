use cast_modifier::{Cast, Shape};
use glam::Vec3;
use mesh_testing::{cube, grid};
use modeling_types::{Modifier, Places};

/// A modifier that goes all the way to a shape with a radius of two meters.
///
/// # Arguments
///
/// * `shape` - The shape.
fn cast(shape: Shape) -> Cast {
    Cast {
        shape,
        factor: 1.0,
        radius: Some(2.0),
    }
}

#[test]
fn everything_goes_on_the_shape() {
    let mut mesh = grid(4);
    let points = mesh.positions_mut().iter_mut();
    points.for_each(|it| *it += Vec3::new(-1.5, 0.5, -1.5));
    let places = Places::default();
    let sphere = cast(Shape::Sphere).apply(&mesh, &places).unwrap();
    assert!(
        sphere
            .positions()
            .iter()
            .all(|it| (it.length() - 2.0).abs() < 1e-4)
    );
    let cylinder = cast(Shape::Cylinder).apply(&mesh, &places).unwrap();
    let points = cylinder.positions().iter();
    assert!(
        points
            .clone()
            .all(|it| (it.with_y(0.0).length() - 2.0).abs() < 1e-4)
    );
    assert!(points.clone().all(|it| it.y == 0.5));
    let cuboid = cast(Shape::Box).apply(&mesh, &places).unwrap();
    let points = cuboid.positions().iter();
    assert!(
        points
            .clone()
            .all(|it| (it.abs().max_element() - 2.0).abs() < 1e-4)
    );
}

#[test]
fn without_a_radius_the_size_stays() {
    let cast = Cast {
        factor: 1.0,
        ..Cast::default()
    };
    let same = cast.apply(&cube(), &Places::default()).unwrap();
    assert!(same.position(0).distance(cube().position(0)) < 1e-5);
}
