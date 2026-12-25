use coding_style::repository;
use std::path::Path;

#[test]
fn every_file_follows_the_rules() {
    let mut folders = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors();
    let root = folders.nth(2).unwrap();
    let files = repository::check(&[root.to_owned()]).unwrap();
    assert!(files.len() > 1, "the files of the project are not found");
    let problems: String = files.iter().map(ToString::to_string).collect();
    assert!(problems.is_empty(), "see CODING_STYLE.md\n{problems}");
}
