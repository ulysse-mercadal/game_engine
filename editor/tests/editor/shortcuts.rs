//! A key does one thing only in a view and a mode.

use crate::modeling::edit_cube;
use crate::window::*;
use editor::Editor;
use editor_api::egui::os::OperatingSystem;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Shape};
use editor_api::{Looks, WorldView};
use scene_editor_types::{RENDER, ToolKey, ToolView, ViewTool, ViewTools};
use std::collections::{HashMap, HashSet};

/// What the menus do to objects, and that the keys do to the mesh while it is edited.
const LEFT_TO_THE_MESH: [&str; 6] = [
    "Supprimer",
    "Masquer ou afficher",
    "Grouper",
    "Nouvel objet",
    "Insérer des clés",
    "Attacher aux os",
];
/// What the menus do to objects, and that the workspace of modeling does by itself, or gives to its own menus: there,
/// Ctrl+P puts an object below another one.
const SAME_IN_MODELING: [&str; 4] = [
    "Supprimer",
    "Grouper",
    "Masquer ou afficher",
    "Attacher aux os",
];

/// What the menus do to objects, and that the keys do to the faces of a sculpture.
const LEFT_TO_THE_SCULPTURE: [&str; 1] = ["Masquer ou afficher"];

/// The keys of each tool of the view, as it is now.
///
/// The tools that share their workspaces also have the keys that go from one to the other.
///
/// # Arguments
///
/// * `editor` - The editor.
fn keys_of_tools(editor: &mut Editor) -> Vec<(&'static str, Vec<ToolKey>)> {
    let selection = editor.selection().clone();
    let session = std::mem::take(editor.session());
    let extensions = editor.provided();
    let view = ToolView {
        world: WorldView::new(editor.world()),
        selection: &selection,
        session: &session,
        extensions,
        looks: &Looks::default(),
    };
    let read = |tool: &dyn ViewTool| {
        let to_take = tool.key().filter(|_| tool.workspace().is_none());
        let to_take = to_take.map(|key| ToolKey::new(Modifiers::NONE, key, tool.label()));
        (
            tool.label(),
            tool.workspace().is_none(),
            to_take,
            tool.keys(&view),
        )
    };
    let tools = extensions.get::<ViewTools>();
    let tools: Vec<_> = tools.filter_map(|tool| tool.call(read)).collect();
    let select = ToolKey::new(Modifiers::NONE, Key::Q, "Select");
    let shared = tools.iter().filter_map(|(_, _, to_take, _)| *to_take);
    let shared: Vec<_> = shared.chain([select]).collect();
    let all = tools.into_iter().map(|(label, is_shared, _, mut keys)| {
        keys.extend(shared.iter().filter(|_| is_shared));
        (label, keys)
    });
    let all = all.collect();
    *editor.session() = session;
    all
}

/// The keys that do several things, or that are the ones of the view.
///
/// # Arguments
///
/// * `keys` - What a tool reads.
fn conflicts(keys: &[ToolKey]) -> Vec<String> {
    let view = [ToolKey::new(
        Modifiers::NONE,
        RENDER,
        "How the scene is drawn",
    )];
    let mut by_shortcut: HashMap<KeyboardShortcut, Vec<&str>> = HashMap::new();
    for key in keys.iter().chain(&view) {
        by_shortcut.entry(key.shortcut).or_default().push(key.label);
    }
    let several = by_shortcut.into_iter().filter(|(_, does)| does.len() > 1);
    several
        .map(|(it, does)| format!("{it:?}: {does:?}"))
        .collect()
}

/// What the menus do with a key that a tool takes, over the view.
///
/// # Arguments
///
/// * `editor` - The editor.
/// * `keys` - What the tool reads.
fn taken_from_menus(editor: &mut Editor, keys: &[ToolKey]) -> HashSet<String> {
    let menus = editor.menu_shortcuts().into_iter();
    let is_taken = |shortcut| keys.iter().any(|key| key.shortcut == shortcut);
    let taken = menus.filter(|(shortcut, _)| is_taken(*shortcut));
    taken.map(|(_, label)| label).collect()
}

/// Panics if a tool of the view has a key that does something else.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `mode` - What the user does.
/// * `left` - What the menus leave to the tool of the workspace of modeling.
fn check(window: &mut Window, mode: &str, left: &[&str]) {
    for (tool, keys) in keys_of_tools(window.state_mut()) {
        let found = conflicts(&keys);
        assert!(found.is_empty(), "{tool}, {mode}: {found:#?}");
        let expected: &[&str] = match tool {
            "Modeling" => left,
            "Sculpt" => &LEFT_TO_THE_SCULPTURE,
            _ => &[],
        };
        let expected: HashSet<_> = expected.iter().map(|it| (*it).to_owned()).collect();
        let taken = taken_from_menus(window.state_mut(), &keys);
        assert_eq!(taken, expected, "{tool}, {mode}");
    }
}

#[test]
fn a_key_does_one_thing_in_a_mode() {
    let mut window = edit_cube();
    for (key, mode) in [
        (Key::Num1, "vertices"),
        (Key::Num2, "edges"),
        (Key::Num3, "faces"),
    ] {
        press(&mut window, Modifiers::NONE, key);
        window.run_steps(1);
        check(&mut window, mode, &LEFT_TO_THE_MESH);
    }
    press(&mut window, Modifiers::NONE, Key::Tab);
    window.run_steps(2);
    check(&mut window, "objects", &SAME_IN_MODELING);
}

#[test]
fn a_key_does_one_thing_in_the_menus() {
    let mut window = open();
    let mut seen = HashMap::new();
    for (shortcut, label) in window.state_mut().menu_shortcuts() {
        let other = seen.insert(shortcut, label.clone());
        assert_eq!(other, None, "{shortcut:?} is also for {label}");
    }
}

/// The texts that the last frame drew.
///
/// # Arguments
///
/// * `window` - The window of the editor.
fn drawn_texts(window: &Window) -> Vec<String> {
    let shapes = window.output().shapes.iter();
    let texts = shapes.filter_map(|it| match &it.shape {
        Shape::Text(text) => Some(text.galley.text().to_owned()),
        _ => None,
    });
    texts.collect()
}

/// The shortcuts of the menus already follow the system.
#[test]
fn the_list_of_shortcuts_has_the_keys_of_the_system() {
    for (system, expected, other) in [
        (OperatingSystem::Mac, "Cmd + Page suivante", "Ctrl"),
        (OperatingSystem::Nix, "Ctrl + Page suivante", "Cmd"),
    ] {
        let mut window = open();
        window.ctx.set_os(system);
        click(&mut window, "Aide");
        click(&mut window, "Raccourcis");
        let texts = drawn_texts(&window);
        let wrong: Vec<_> = texts.iter().filter(|it| it.contains(other)).collect();
        assert!(wrong.is_empty(), "{system:?}: {wrong:?}");
        assert!(texts.iter().any(|it| it == expected), "{texts:?}");
    }
}
