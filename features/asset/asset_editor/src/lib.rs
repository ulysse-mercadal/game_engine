//! The files of the project, to look for, to add to the scene and to bring from elsewhere.

mod browser;
mod folders;
mod import;
mod plan;

use asset_editor_types::{AssetKind, AssetKinds};
use browser::Browser;
use editor_api::ui_kit::Icon;
use editor_api::{EditorPlugin, EditorRegistrar, Place, WorldView, export_editor_plugin};
use engine_api::Manifest;

#[derive(Default)]
struct AssetEditor;

export_editor_plugin!(AssetEditor);

impl EditorPlugin for AssetEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("asset_editor", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.panel("asset.browser", Place::Bottom, Browser::default());
        registrar.extension_point::<AssetKinds>();
        for kind in KINDS {
            registrar.provide::<AssetKinds>(Box::new(kind));
        }
    }
}

/// Files that the engine itself reads, and that no feature has for itself.
#[derive(Clone, Copy)]
struct PlainKind {
    id: &'static str,
    label: &'static str,
    icon: Icon,
    extensions: &'static [&'static str],
}

const KINDS: [PlainKind; 2] = [
    PlainKind {
        id: "asset.image",
        label: "Images",
        icon: Icon::Texture,
        extensions: &["png", "jpg", "jpeg"],
    },
    PlainKind {
        id: "asset.shader",
        label: "Shaders",
        icon: Icon::Script,
        extensions: &["wgsl"],
    },
];

impl AssetKind for PlainKind {
    fn id(&self) -> &'static str {
        self.id
    }

    fn label(&self) -> &'static str {
        self.label
    }

    fn icon(&self) -> Icon {
        self.icon
    }

    fn extensions(&self, _: WorldView) -> Vec<String> {
        self.extensions.iter().map(|it| (*it).to_owned()).collect()
    }
}
