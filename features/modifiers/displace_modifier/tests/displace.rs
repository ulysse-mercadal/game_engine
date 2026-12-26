use displace_modifier::{Direction, Displace, Pattern};
use edit_mesh_types::{Domain, EditMesh, Weight, Weights, names};
use glam::{Vec2, Vec3};
use image::{GrayImage, ImageBuffer, ImageFormat, Luma};
use mesh_testing::{assert_closed, cube, grid};
use modeling_types::{FileContent, Modifier, Places};
use std::collections::HashSet;
use std::io::Cursor;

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

/// An image that is black on its left half and white on its right one.
fn two_halves() -> Vec<u8> {
    let light = |across, _| Luma([if across < 4 { 0 } else { 255 }]);
    let mut file = Cursor::new(Vec::new());
    let image = GrayImage::from_fn(8, 8, light);
    image.write_to(&mut file, ImageFormat::Png).unwrap();
    file.into_inner()
}

/// What pushes a mesh up by what `relief.png` shows, by a meter where it is white.
fn relief() -> Displace {
    Displace {
        pattern: Pattern::Image,
        image: "relief.png".into(),
        direction: Direction::Y,
        strength: 1.0,
        middle: 0.0,
        ..Displace::default()
    }
}

/// A mesh with the relief of an image, or why it has none.
///
/// # Arguments
///
/// * `displace` - The settings.
/// * `mesh` - The mesh before.
/// * `file` - The content of `relief.png`.
fn with_relief(displace: &Displace, mesh: &EditMesh, file: Vec<u8>) -> Result<EditMesh, String> {
    let places = Places::default().with_file("relief.png", FileContent::new(Ok(file)));
    let result = displace.apply(mesh, &places);
    result.map_err(|error| error.to_string())
}

/// Halfway between two pixels, the height is their mean. The image is repeated, so its two sides touch.
#[test]
fn an_image_gives_the_relief() {
    let mesh = grid(4);
    let result = with_relief(&relief(), &mesh, two_halves()).unwrap();
    for (vertex, position) in result.positions().iter().enumerate() {
        let before = mesh.positions()[vertex];
        let height = match (before.x * 4.0).round() as i32 {
            -1 => 0.0,
            1 => 1.0,
            _ => 0.5,
        };
        assert!(position.distance(before + Vec3::Y * height) < 1e-5);
    }
}

/// Around each corner of the cube, one face is at a white place and the two others are at a black one.
#[test]
fn a_vertex_on_a_seam_gets_the_mean_of_its_places() {
    let mut mesh = cube();
    let mut seen = HashSet::new();
    let corners = 0..mesh.count(Domain::Corner) as u32;
    let uvs = corners.map(|corner| match seen.insert(mesh.corner_vertex(corner)) {
        true => Vec2::new(0.75, 0.5),
        false => Vec2::new(0.25, 0.5),
    });
    let uvs = uvs.collect();
    mesh.set_values(Domain::Corner, names::UV, uvs).unwrap();
    let result = with_relief(&relief(), &mesh, two_halves()).unwrap();
    for (after, before) in result.positions().iter().zip(mesh.positions()) {
        assert!(after.distance(*before + Vec3::Y / 3.0) < 1e-5);
    }
}

#[test]
fn an_image_that_cannot_be_laid_says_why() {
    let refused =
        |displace: &Displace, mesh: &EditMesh, file| with_relief(displace, mesh, file).unwrap_err();
    let no_image = Displace {
        image: String::new(),
        ..relief()
    };
    let why = refused(&no_image, &grid(1), two_halves());
    assert_eq!(why, "choose an image");
    let why = refused(&relief(), &grid(1), b"not an image".to_vec());
    assert_eq!(why, "the image cannot be read");
    let no_uv = EditMesh::new(grid(1).positions().to_vec(), &[vec![0, 1, 3, 2]], &[]).unwrap();
    let why = refused(&relief(), &no_uv, two_halves());
    assert_eq!(why, "the mesh has no texture coordinates");
}

/// An image of 3 pixels by 2, each with its own light, which only 16 bits can tell apart.
#[test]
fn each_pixel_is_at_its_place() {
    let light = |across, down| (across + 3 * down) as u16;
    let image = ImageBuffer::from_fn(3, 2, |across, down| Luma([light(across, down)]));
    let mut file = Cursor::new(Vec::new());
    image.write_to(&mut file, ImageFormat::Png).unwrap();
    let file = file.into_inner();
    let mut mesh = grid(1);
    for (across, down) in [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)] {
        for turns in [Vec2::ZERO, Vec2::new(-1.0, 2.0)] {
            let middle = Vec2::new(across as f32 + 0.5, down as f32 + 0.5);
            let uvs = mesh.values_mut::<Vec2>(Domain::Corner, names::UV);
            uvs.fill(middle / Vec2::new(3.0, 2.0) + turns);
            let displace = Displace {
                strength: f32::from(u16::MAX),
                ..relief()
            };
            let result = with_relief(&displace, &mesh, file.clone()).unwrap();
            let heights = result.positions().iter().map(|it| it.y);
            for height in heights {
                assert!((height - f32::from(light(across, down))).abs() < 0.01);
            }
        }
    }
}

/// A vertex without a face, and one whose place in the image is not a number.
#[test]
fn a_vertex_without_a_place_in_the_image_stays() {
    let mut positions = grid(1).positions().to_vec();
    positions.push(Vec3::X * 9.0);
    let mut mesh = EditMesh::new(positions, &[vec![0, 1, 3, 2]], &[]).unwrap();
    let uvs = mesh.values_mut::<Vec2>(Domain::Corner, names::UV);
    uvs.fill(Vec2::new(0.75, 0.5));
    uvs[0] = Vec2::NAN;
    let displace = Displace {
        middle: 0.5,
        ..relief()
    };
    let result = with_relief(&displace, &mesh, two_halves()).unwrap();
    let moves = result.positions().iter().zip(mesh.positions());
    let moves: Vec<_> = moves.map(|(after, before)| after.y - before.y).collect();
    assert_eq!(moves, [0.0, 0.5, 0.5, 0.5, 0.0]);
}

/// The settings keep the last image that was read: another one has to replace it.
#[test]
fn another_image_replaces_the_one_that_was_read() {
    let displace = relief();
    let mesh = grid(4);
    let first = with_relief(&displace, &mesh, two_halves()).unwrap();
    let mut file = Cursor::new(Vec::new());
    let black = GrayImage::new(2, 2);
    black.write_to(&mut file, ImageFormat::Png).unwrap();
    let flat = with_relief(&displace, &mesh, file.into_inner()).unwrap();
    assert_eq!(flat.positions(), mesh.positions());
    let again = with_relief(&displace, &mesh, two_halves()).unwrap();
    assert_eq!(again.positions(), first.positions());
}

/// The file is read only for the pattern that shows it.
#[test]
fn only_the_pattern_of_an_image_reads_it() {
    assert_eq!(relief().files(), ["relief.png"]);
    let clouds = Displace {
        pattern: Pattern::Clouds,
        ..relief()
    };
    assert!(clouds.files().is_empty());
}
