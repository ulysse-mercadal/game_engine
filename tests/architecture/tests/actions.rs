//! Checks that what the user does in a panel is an action, that an AI can do too.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// How many times each file of a panel can still change the scene by itself. A count only goes
/// down, and its line leaves the list at 0.
const LEFT: &str = include_str!("../direct_changes.txt");

/// What only panels, tools and what is drawn over the view have.
const CONTEXTS: [&str; 2] = ["PanelContext", "ToolContext"];
/// What they can ask for besides an action. It changes nothing that the user has to undo. Giving
/// the commands to something else counts as a change, since it can then do anything.
const ALLOWED: [&str; 14] = [
    ".act(",
    ".act_as(",
    ".act_during(",
    ".act_late(",
    ".request(",
    ".preview_act(",
    ".preview(",
    ".hold(",
    ".hold_shortcut(",
    ".hold_shortcuts(",
    ".files_changed(",
    ".open_workspace(",
    ".has_actions(",
    ".take",
];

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

/// How many times the code of a panel changes the scene without an action. A call can be on several
/// lines.
///
/// # Arguments
///
/// * `code` - The whole file.
fn count_changes(code: &str) -> usize {
    let code: String = code.split_whitespace().collect();
    if !CONTEXTS.iter().any(|context| code.contains(context)) {
        return 0;
    }
    let uses = code.match_indices(".commands");
    let uses = uses.map(|(start, found)| &code[start + found.len()..]);
    let is_change = |after: &&str| !ALLOWED.iter().any(|allowed| after.starts_with(allowed));
    uses.filter(is_change).count()
}

/// The files where a panel changes the scene by itself, from the root of the repository.
fn direct_changes() -> BTreeMap<String, usize> {
    let root = root();
    let mut found = BTreeMap::new();
    visit(&root.join("features"), &mut |path| {
        let code = std::fs::read_to_string(path).expect("the file can be read");
        let count = count_changes(&code);
        if count > 0 {
            let path = path.strip_prefix(&root).expect("it is inside");
            found.insert(path.to_string_lossy().replace('\\', "/"), count);
        }
    });
    found
}

#[test]
fn panels_change_the_scene_with_actions() {
    let left = LEFT.lines().map(|line| {
        let (count, path) = line.split_once(' ').expect("a count, then a path");
        (path.to_owned(), count.parse().expect("a count"))
    });
    let left: BTreeMap<String, usize> = left.collect();
    let found = direct_changes();
    let is_new = |(path, count): &(&String, &usize)| left.get(*path).is_none_or(|it| it < count);
    let new: Vec<_> = found.iter().filter(is_new).collect();
    assert!(
        new.is_empty(),
        "make an `Action` of what these do: {new:#?}"
    );
    let lines = found
        .iter()
        .map(|(path, count)| format!("{count} {path}\n"));
    let lines: String = lines.collect();
    assert!(
        found == left,
        "`direct_changes.txt` can go down to:\n{lines}"
    );
}

#[test]
fn only_what_changes_the_scene_is_counted() {
    let panel = |code: &str| count_changes(&format!("fn ui(ctx: &mut PanelContext) {{ {code} }}"));
    assert_eq!(panel("ctx.commands.act(&action); ctx.commands.hold(x);"), 0);
    assert_eq!(panel("ctx.commands\n    .run(label, change);"), 1);
    assert_eq!(panel("edit.run(ctx.world, ctx.commands, session);"), 1);
    assert_eq!(
        count_changes("fn run(ctx: &mut ActionContext) { ctx.commands.run(); }"),
        0
    );
}
