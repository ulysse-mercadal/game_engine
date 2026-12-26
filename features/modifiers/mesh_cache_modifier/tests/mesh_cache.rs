use edit_mesh_types::EditMesh;
use glam::Vec3;
use mesh_cache_modifier::{MeshCache, Up};
use mesh_testing::mesh;
use modeling_types::{FileContent, Modifier, ModifierError, Places};

const FILE: &str = "waves.mdd";

/// Two vertices in three images: the vertex `v` of the image `i` is at `[i, v, 10]`.
fn places() -> impl Iterator<Item = f32> {
    let images = (0..3).flat_map(|image| (0..2).map(move |vertex| [image, vertex, 10]));
    images.flatten().map(|number| number as f32)
}

/// A MDD file.
fn mdd() -> Vec<u8> {
    let start = [3_i32, 2].into_iter().flat_map(i32::to_be_bytes);
    let numbers = [0.0, 0.5, 1.0].into_iter().chain(places());
    start.chain(numbers.flat_map(f32::to_be_bytes)).collect()
}

/// A PC2 file.
fn pc2() -> Vec<u8> {
    let mut file = b"POINTCACHE2\0".to_vec();
    file.extend([1_i32, 2].into_iter().flat_map(i32::to_le_bytes));
    file.extend([0.0_f32, 1.0].into_iter().flat_map(f32::to_le_bytes));
    file.extend(3_i32.to_le_bytes());
    file.extend(places().flat_map(f32::to_le_bytes));
    file
}

/// The mesh with two vertices once the modifier is applied.
///
/// # Arguments
///
/// * `cache` - The settings, without the name of the file.
/// * `file` - What is in the file.
///
/// # Errors
///
/// Fails if the modifier does.
fn apply(cache: &MeshCache, file: Vec<u8>) -> Result<EditMesh, ModifierError> {
    let cache = MeshCache {
        file: FILE.to_owned(),
        ..cache.clone()
    };
    let line = mesh(&[[0.0; 3], [1.0; 3]], &[], &[[0, 1]]);
    cache.apply(
        &line,
        &Places::default().with_file(FILE, FileContent::new(Ok(file))),
    )
}

#[test]
fn both_formats_give_the_same_places() {
    for file in [mdd(), pc2()] {
        for (image, x) in [
            (0.0, 0.0),
            (1.0, 1.0),
            (1.25, 1.25),
            (2.0, 2.0),
            (9.0, 2.0),
            (-1.0, 0.0),
        ] {
            let cache = MeshCache {
                image,
                ..MeshCache::default()
            };
            let made = apply(&cache, file.clone()).unwrap();
            assert_eq!(
                made.positions(),
                [Vec3::new(x, 0.0, 10.0), Vec3::new(x, 1.0, 10.0)]
            );
        }
    }
}

#[test]
fn the_axis_that_goes_up_and_the_strength_count() {
    let half = MeshCache {
        up: Up::Z,
        strength: 0.5,
        ..MeshCache::default()
    };
    let made = apply(&half, mdd()).unwrap();
    assert_eq!(
        made.positions(),
        [Vec3::new(0.0, 5.0, 0.0), Vec3::new(0.5, 5.5, 0.0)]
    );
}

#[test]
fn a_file_that_cannot_be_used_says_why() {
    let cache = MeshCache::default();
    let nothing = cache.apply(&EditMesh::default(), &Places::default());
    assert_eq!(nothing.unwrap_err().to_string(), "choose a file");
    for file in [mdd(), pc2()] {
        for length in 0..file.len() {
            assert!(
                apply(&cache, file[..length].to_vec()).is_err(),
                "{length} bytes"
            );
        }
    }
    let huge = [i32::MAX, i32::MAX].into_iter().flat_map(i32::to_be_bytes);
    assert!(apply(&cache, huge.collect()).is_err());
    let cache = MeshCache {
        file: FILE.to_owned(),
        ..cache
    };
    let ready = Places::default().with_file(FILE, FileContent::new(Ok(mdd())));
    let error = cache.apply(&mesh_testing::cube(), &ready).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the file is for a mesh with more or fewer vertices"
    );
    let gone = Places::default().with_file(FILE, FileContent::new(Err("it is gone".to_owned())));
    let error = cache.apply(&mesh_testing::cube(), &gone).unwrap_err();
    assert_eq!(error.to_string(), "it is gone");
}
