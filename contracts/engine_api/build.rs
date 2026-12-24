//! Computes the build id compared by the host before it loads a plugin.

use std::collections::hash_map::DefaultHasher;
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT: &str = "../..";

/// Everything that can change the layout of a type shared with plugins, along
/// with the compiler and the profile.
const SOURCES: [&str; 5] = [
    "contracts/engine_api",
    "core/ecs/src",
    "core/ecs_derive/src",
    "Cargo.toml",
    "Cargo.lock",
];

fn main() {
    let mut hasher = DefaultHasher::new();
    compiler_version().hash(&mut hasher);
    for variable in ["TARGET", "PROFILE", "OPT_LEVEL", "DEBUG"] {
        env::var(variable).unwrap_or_default().hash(&mut hasher);
    }
    for source in SOURCES {
        let path = Path::new(ROOT).join(source);
        println!("cargo::rerun-if-changed={}", path.display());
        hash_path(&path, &mut hasher);
    }
    println!("cargo::rustc-env=ENGINE_BUILD_ID={}", hasher.finish());
}

fn compiler_version() -> Vec<u8> {
    let compiler = env::var_os("RUSTC").expect("cargo sets RUSTC");
    let output = Command::new(compiler).arg("-vV").output();
    output.expect("the compiler can run").stdout
}

fn hash_path(path: &Path, hasher: &mut DefaultHasher) {
    if !path.is_dir() {
        fs::read(path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
            .hash(hasher);
        return;
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(path)
        .unwrap_or_else(|error| panic!("cannot list {}: {error}", path.display()))
        .filter_map(|entry| Some(entry.ok()?.path()))
        .collect();
    entries.sort();
    for entry in entries {
        hash_path(&entry, hasher);
    }
}
