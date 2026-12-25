//! Keeps the crates apart, so that a feature can change or go away without the others.

use serde_json::Value;
use std::collections::BTreeMap;
use std::process::Command;

/// What a crate is, from its folder and its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// What plugins are built against.
    Contract,
    /// The engine, the editor, and the player.
    Program,
    /// The hidden half of a feature.
    Logic,
    /// The visible half of a feature.
    Editor,
    /// What features share: components and assets.
    Types,
    /// The same, for passes.
    RenderTypes,
    /// The same, for panels.
    EditorTypes,
    /// For those who develop the engine. Nobody else gets it.
    Tool,
}

struct Crate {
    kind: Kind,
    /// Without those of its tests.
    dependencies: Vec<String>,
    /// How it is built: `cdylib`, `lib`...
    outputs: Vec<String>,
}

/// Every crate of the repository, by name.
fn crates() -> BTreeMap<String, Crate> {
    let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml");
    let arguments = ["metadata", "--no-deps", "--offline", "--format-version=1"];
    let output = Command::new(env!("CARGO"))
        .args(arguments)
        .args(["--manifest-path", manifest])
        .output()
        .expect("cargo runs");
    let problem = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{problem}");
    let metadata: Value = serde_json::from_slice(&output.stdout).expect("cargo describes them");
    let root = text(&metadata["workspace_root"]).replace('\\', "/");
    let packages = metadata["packages"].as_array().expect("there are crates");
    let crates = packages.iter().map(|package| {
        let name = text(&package["name"]);
        let folder = text(&package["manifest_path"]).replace('\\', "/");
        let folder = folder.strip_prefix(&root).expect("it is in the repository");
        let description = Crate {
            kind: kind(folder.trim_start_matches('/'), &name),
            dependencies: dependencies(package),
            outputs: outputs(package),
        };
        (name, description)
    });
    crates.collect()
}

/// The text of a value.
///
/// # Arguments
///
/// * `value` - The value.
fn text(value: &Value) -> String {
    value.as_str().expect("it is a text").to_owned()
}

/// The items of a value, or nothing if it is not a list.
///
/// # Arguments
///
/// * `value` - The value.
fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// What a crate needs, without what only its tests do.
///
/// # Arguments
///
/// * `package` - The crate, as cargo describes it.
fn dependencies(package: &Value) -> Vec<String> {
    let all = list(&package["dependencies"]);
    let needed = all.filter(|it| it["kind"] != "dev");
    needed.map(|it| text(&it["name"])).collect()
}

/// The kinds of libraries that a crate makes.
///
/// # Arguments
///
/// * `package` - The crate, as cargo describes it.
fn outputs(package: &Value) -> Vec<String> {
    let targets = list(&package["targets"]);
    let kinds = targets.flat_map(|target| list(&target["crate_types"]));
    kinds.map(text).collect()
}

/// What a crate is, from where it is and how it is called.
///
/// # Arguments
///
/// * `folder` - Its folder, from the one of the repository.
/// * `name` - Its name.
fn kind(folder: &str, name: &str) -> Kind {
    let top = folder.split('/').next().unwrap_or_default();
    match top {
        "contracts" => Kind::Contract,
        "tests" | "tools" => Kind::Tool,
        "features" if name.ends_with("_render_types") => Kind::RenderTypes,
        "features" if name.ends_with("_editor_types") => Kind::EditorTypes,
        "features" if name.ends_with("_types") => Kind::Types,
        "features" if name.ends_with("_editor") => Kind::Editor,
        "features" => Kind::Logic,
        "core" | "editor" | "player" => Kind::Program,
        _ => panic!("nothing says who may use the crates of `{top}`"),
    }
}

/// Whether a crate may depend on another one of the repository. The programs other than
/// the editor do without what is only for editing. The types that features share must
/// not need the renderer, because the code of a game uses them.
///
/// # Arguments
///
/// * `user` - The name of the crate.
/// * `kind` - What it is.
/// * `name` - The name of the other one.
/// * `other` - What the other one is.
fn may_use(user: &str, kind: Kind, name: &str, other: Kind) -> bool {
    use Kind::*;
    match kind {
        Contract => below(user).contains(&name),
        Program if user == "editor" => matches!(other, Contract | Program),
        Program => matches!(other, Contract | Program) && !is_for_editing(name),
        Types => other == Types || name == "engine_api",
        RenderTypes => matches!(other, Types | RenderTypes) || is_for_drawing(name),
        Logic => matches!(other, Types | RenderTypes) || is_for_drawing(name),
        EditorTypes | Editor => {
            matches!(other, Types | RenderTypes | EditorTypes)
                || is_for_drawing(name)
                || name == "editor_api"
        }
        Tool => true,
    }
}

/// What a contract is made of. Plugins could reach whatever it depends on.
///
/// # Arguments
///
/// * `contract` - The name of the contract.
fn below(contract: &str) -> &'static [&'static str] {
    match contract {
        "engine_api" => &["ecs"],
        "render_api" => &["engine_api"],
        "editor_api" => &["engine_api", "render_api", "ui_kit"],
        _ => &[],
    }
}

/// Whether a crate is only for the editor.
///
/// # Arguments
///
/// * `name` - The name of the crate.
fn is_for_editing(name: &str) -> bool {
    ["editor", "editor_api", "ui_kit"].contains(&name)
}

/// Whether what draws may use a contract.
///
/// # Arguments
///
/// * `name` - The name of the contract.
fn is_for_drawing(name: &str) -> bool {
    ["engine_api", "render_api"].contains(&name)
}

/// Whether crates of this kind are in the folder of a feature.
///
/// # Arguments
///
/// * `kind` - The kind of crate.
fn is_in_a_feature(kind: Kind) -> bool {
    !matches!(kind, Kind::Contract | Kind::Program | Kind::Tool)
}

/// Checks each dependency on another crate of the repository. Those from outside are
/// free.
#[test]
fn crates_only_depend_on_those_that_they_may_use() {
    let crates = crates();
    let mut wrong = Vec::new();
    for (name, user) in &crates {
        for used in &user.dependencies {
            let Some(other) = crates.get(used) else {
                continue;
            };
            if !may_use(name, user.kind, used, other.kind) {
                wrong.push(format!(
                    "{name} ({:?}) may not use {used} ({:?}), see `may_use`",
                    user.kind, other.kind
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Another version of these would have its own types, or its own window.
#[test]
fn features_get_shared_libraries_from_the_contracts() {
    const SHARED: [&str; 6] = ["bevy_ecs", "eframe", "egui", "egui-wgpu", "wgpu", "winit"];
    let crates = crates();
    let features = crates.iter().filter(|(_, it)| is_in_a_feature(it.kind));
    for (name, feature) in features {
        let mut used = feature.dependencies.iter();
        let shared = used.find(|it| SHARED.contains(&it.as_str()));
        assert_eq!(shared, None, "{name} has its own");
    }
}

#[test]
fn only_plugins_are_loaded_while_the_engine_runs() {
    for (name, it) in crates() {
        let is_plugin = matches!(it.kind, Kind::Logic | Kind::Editor);
        let is_loaded = it.outputs.iter().any(|output| output == "cdylib");
        let is_right = is_plugin == is_loaded || it.kind == Kind::Tool;
        assert!(
            is_right,
            "{name}: is a `cdylib`: {is_loaded}, is a plugin: {is_plugin}"
        );
    }
}

#[test]
fn every_kind_of_crate_is_known() {
    let crates = crates();
    for (name, kind) in [
        ("engine_api", Kind::Contract),
        ("editor", Kind::Program),
        ("light", Kind::Logic),
        ("light_editor", Kind::Editor),
        ("light_types", Kind::Types),
        ("light_render_types", Kind::RenderTypes),
        ("scene_editor_types", Kind::EditorTypes),
        ("render_testing", Kind::Tool),
        ("snapshot", Kind::Tool),
    ] {
        assert_eq!(crates[name].kind, kind, "{name}");
    }
}
