//! Checks that what the user does in a panel is an action, that an AI can do too.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The files whose panels still change the scene by themselves. A file never comes in this list,
/// and leaves it once what it does is an action.
const LEFT: &str = include_str!("../direct_changes.txt");

/// What only panels and the tools of the view have.
const CONTEXTS: [&str; 2] = ["PanelContext", "ToolContext"];
/// How they change the scene without an action. A call can be on several lines, so these have no
/// space.
const CHANGES: [&str; 2] = ["commands.run(", "commands.drag("];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Gives every file of code below a folder.
///
/// # Arguments
///
/// * `folder` - Where to look.
/// * `see` - Gets the path of each one.
fn visit(folder: &Path, see: &mut impl FnMut(&Path)) {
    for entry in std::fs::read_dir(folder).expect("the folder can be read") {
        let path = entry.expect("the folder can be read").path();
        if path.is_dir() {
            visit(&path, see);
        } else if path.extension().is_some_and(|it| it == "rs") {
            see(&path);
        }
    }
}

/// The files where a panel changes the scene by itself, from the root of the repository.
fn direct_changes() -> BTreeSet<String> {
    let root = root();
    let mut found = BTreeSet::new();
    visit(&root.join("features"), &mut |path| {
        let code = std::fs::read_to_string(path).expect("the file can be read");
        let code: String = code.split_whitespace().collect();
        let has = |texts: &[&str]| texts.iter().any(|text| code.contains(text));
        if has(&CONTEXTS) && has(&CHANGES) {
            let path = path.strip_prefix(&root).expect("it is inside");
            found.insert(path.to_string_lossy().replace('\\', "/"));
        }
    });
    found
}

#[test]
fn panels_change_the_scene_with_actions() {
    let left: BTreeSet<_> = LEFT.lines().map(str::to_owned).collect();
    let found = direct_changes();
    let new: Vec<_> = found.difference(&left).collect();
    assert!(
        new.is_empty(),
        "make an `Action` of what these do: {new:#?}"
    );
    let done: Vec<_> = left.difference(&found).collect();
    assert!(
        done.is_empty(),
        "take these out of `direct_changes.txt`: {done:#?}"
    );
}
