//! Shows the settings of the modifier "Mesh cache".

mod cache_files;

use asset_editor_types::AssetKinds;
use cache_files::CacheFiles;
use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, export_editor_plugin,
};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.mesh_cache";

#[derive(Default)]
struct MeshCacheEditor;

export_editor_plugin!(MeshCacheEditor);

impl EditorPlugin for MeshCacheEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("mesh_cache_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("mesh_cache_modifier")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.component(look());
        registrar.provide::<ModifierLooks>(Box::new(ModifierLook {
            component: COMPONENT,
            group: ModifierLook::DATA,
        }));
        registrar.provide::<AssetKinds>(Box::new(CacheFiles));
    }
}

/// How the settings are shown.
fn look() -> ComponentLook {
    let file = FieldLook::new("file", "File").kind(FieldKind::File(CacheFiles::ID));
    let up = FieldLook::new("up", "Axis that goes up").variants(&[("Y", "Y"), ("Z", "Z")]);
    let strength = FieldLook::new("strength", "Strength").limits(0.0, 1.0);
    ComponentLook::new(COMPONENT, Icon::Animation)
        .named("Mesh cache")
        .added_elsewhere()
        .field(file)
        .field(FieldLook::new("image", "Frame").at_least(0.0).decimals(2))
        .field(up)
        .field(strength.decimals(2))
        .field(FieldLook::new("group", "Group of vertices"))
        .main(&["file", "image"])
}
