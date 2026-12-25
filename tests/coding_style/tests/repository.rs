use coding_style::repository;
use std::path::Path;

#[test]
fn the_files_of_the_list_follow_the_rules() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let list = include_str!("../checked.txt").lines();
    let paths: Vec<_> = list.map(|path| root.join(path)).collect();
    let files = repository::check(&paths).unwrap();
    let problems: String = files.iter().map(ToString::to_string).collect();
    assert!(problems.is_empty(), "see CODING_STYLE.md\n{problems}");
}
