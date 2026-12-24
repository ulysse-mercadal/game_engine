//! Changes the language of the editor. It is the same for a whole program, so this is not
//! with the other tests.

#[expect(dead_code)]
#[path = "../editor/window.rs"]
mod window;

use editor_api::ui_kit::{Language, language};
use egui_kittest::kittest::NodeT;
use std::collections::BTreeSet;
use window::{Window, click, find, open};

/// Every text of the window.
fn texts(window: &Window) -> BTreeSet<String> {
    let nodes = window.root().children_recursive();
    let texts = nodes.flat_map(|node| {
        let node = node.accesskit_node();
        [node.label(), node.value()].map(|text| text.map(|text| text.to_string()))
    });
    texts.flatten().collect()
}

fn has(window: &Window, wanted: &str) -> bool {
    texts(window).contains(wanted)
}

#[test]
fn the_language_changes_while_the_editor_runs() {
    let mut window = open();
    let world = window.state().world();
    let objects = ["Lamp", "Sun"].map(|name| find(world, name));
    window.state_mut().selection().select_all(objects);
    window.run_steps(3);
    assert!(has(&window, "2 objets") && has(&window, "Hiérarchie"));

    click(&mut window, "Affichage");
    click(&mut window, "English");
    assert_eq!(language(), Language::English);
    assert!(has(&window, "2 objects") && has(&window, "Hierarchy"));
    for menu in ["File", "Edit", "Scene", "View", "Panels", "Help"] {
        click(&mut window, menu);
        let is_french = |text: &String| text.contains(['é', 'è', 'ê', 'à', 'ç']);
        let french: Vec<_> = texts(&window).into_iter().filter(is_french).collect();
        // The name of the language is in the menu.
        let expected: &[&str] = if menu == "View" { &["Français"] } else { &[] };
        assert_eq!(french, expected, "in {menu}");
        click(&mut window, menu);
    }

    click(&mut window, "View");
    click(&mut window, "Français");
    assert!(has(&window, "2 objets") && !has(&window, "Hierarchy"));
}
