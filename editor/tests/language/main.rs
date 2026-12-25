//! Changes the language of the editor. It is the same for a whole program, so this is not
//! with the other tests.

#[expect(dead_code)]
#[path = "../editor/window.rs"]
mod window;

use editor_api::ui_kit::{Language, language};
use egui_kittest::kittest::NodeT;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use window::{Window, click, find, open};

/// Every text of the window.
///
/// # Arguments
///
/// * `window` - The window.
fn texts(window: &Window) -> BTreeSet<String> {
    let nodes = window.root().children_recursive();
    let texts = nodes.flat_map(|node| {
        let node = node.accesskit_node();
        [node.label(), node.value()].map(|text| text.map(|text| text.to_string()))
    });
    texts.flatten().collect()
}

/// Whether a text is in the window.
///
/// # Arguments
///
/// * `window` - The window.
/// * `wanted` - The text.
fn has(window: &Window, wanted: &str) -> bool {
    texts(window).contains(wanted)
}

/// The texts of every plugin are together once they are loaded.
#[test]
fn plugins_translate_the_same_text_in_the_same_way() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let folders = |path: &Path| {
        let entries = std::fs::read_dir(path).expect("the folder is there");
        entries.map(|entry| entry.expect("it can be read").path())
    };
    let plugins = folders(&root.join("features")).filter(|path| path.is_dir());
    let plugins = plugins.flat_map(|path| folders(&path).collect::<Vec<_>>());
    let files = plugins.map(|plugin| plugin.join("texts/fr.json"));
    let shared = root.join("contracts/ui_kit/texts/fr.json");
    let mut known = BTreeMap::new();
    for file in files.chain([shared]).filter(|file| file.exists()) {
        let texts = std::fs::read_to_string(&file).expect("the texts can be read");
        let texts: BTreeMap<String, String> = serde_json::from_str(&texts).expect("it is valid");
        for (english, french) in texts {
            let other = known
                .entry(english)
                .or_insert((french.clone(), file.clone()));
            assert_eq!(
                other.0,
                french,
                "in {} and {}",
                other.1.display(),
                file.display()
            );
        }
    }
    assert!(!known.is_empty());
}

/// The name of a language is always in this language.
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
        let expected: &[&str] = if menu == "View" { &["Français"] } else { &[] };
        assert_eq!(french, expected, "in {menu}");
        click(&mut window, menu);
    }

    click(&mut window, "View");
    click(&mut window, "Français");
    assert!(has(&window, "2 objets") && !has(&window, "Hierarchy"));
}
