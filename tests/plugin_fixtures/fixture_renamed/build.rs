//! Lets the reload test build a second version of the fixtures.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(second_version)");
    println!("cargo::rerun-if-env-changed=FIXTURE_SECOND_VERSION");
    if std::env::var_os("FIXTURE_SECOND_VERSION").is_some() {
        println!("cargo::rustc-cfg=second_version");
    }
}
