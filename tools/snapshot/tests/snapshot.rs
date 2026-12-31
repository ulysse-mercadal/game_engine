//! From a file on the disk to pixels, with every graphics API of the machine.

use std::path::Path;
#[cfg(unix)]
use std::{ffi::OsStr, os::unix::ffi::OsStrExt, process::Command};

const SIZE: [u32; 2] = [320, 240];

#[test]
fn a_gltf_file_is_drawn_like_the_reference() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let model = tests.join("../../../assets/models/crates.gltf");
    for gpu in render_testing::all() {
        let snapshot = snapshot::draw(gpu, &model, SIZE);
        let snapshot = snapshot.unwrap();
        assert!(snapshot.warnings.is_empty(), "{:?}", snapshot.warnings);
        let reference = tests.join("images/crates.png");
        render_testing::compare(&snapshot.pixels, SIZE, &reference);
    }
}

#[test]
fn a_file_that_does_not_exist_is_an_error() {
    let missing = Path::new("nothing.gltf");
    let result = snapshot::draw(render_testing::any(), missing, SIZE);
    let error = result.err().unwrap().to_string();
    assert!(error.contains("cannot be read"), "{error}");
}

#[cfg(unix)]
#[test]
fn a_path_can_be_in_any_encoding() {
    let missing: &OsStr = OsStrExt::from_bytes(b"missing\xff.glb");
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let mut program = Command::new(env!("CARGO_BIN_EXE_snapshot"));
    let result = program
        .arg(missing)
        .arg(folder.join("missing.png"))
        .output();
    let result = result.unwrap();
    let errors = String::from_utf8_lossy(&result.stderr);
    assert_eq!(result.status.code(), Some(1), "{errors}");
    assert!(errors.starts_with("missing"), "{errors}");
}
