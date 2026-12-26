//! The workspace to make games for several players: the game twice, its protocol, the network
//! to simulate, and what goes through it.

mod actions;
mod blocks;
mod code;
mod file;
mod games;
mod link;
mod looks;
mod ports;
mod protocol;
mod traffic;
mod trial;

use asset_editor_types::{AssetKind, AssetKinds};
use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    EditorPlugin, EditorRegistrar, Place, Workspace, WorkspaceGroup, WorldView,
    export_editor_plugin,
};
use engine_api::Manifest;
use games::GameView;
use link::LinkPanel;
use network_editor_types::{EffectLooks, FunctionLooks, LinkPresets, NameLooks, ReadyBlocks};
use protocol::ProtocolPanel;
use traffic::TrafficPanel;

#[derive(Default)]
struct NetworkEditor;

export_editor_plugin!(NetworkEditor);

impl EditorPlugin for NetworkEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("network_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("network")
            .depends_on("scene")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        let workspace = Workspace::new("network", "Network", Icon::Link)
            .group(WorkspaceGroup::Test)
            .order(40)
            .panel("network.first", Place::Center)
            .wide_panel("network.link", Place::Right, 320.0)
            .split_panel("network.protocol", Place::Below("network.first"), 0.55)
            .split_panel("network.second", Place::Beside("network.first"), 0.5)
            .split_panel("network.traffic", Place::Beside("network.protocol"), 0.4)
            .with_own_tools()
            .with_own_play();
        registrar.workspace(workspace);
        registrar.workspace_panel("network.first", GameView::first());
        registrar.workspace_panel("network.second", GameView::second());
        registrar.workspace_panel("network.protocol", ProtocolPanel::default());
        registrar.workspace_panel("network.link", LinkPanel);
        registrar.workspace_panel("network.traffic", TrafficPanel::default());
        registrar.provide::<AssetKinds>(Box::new(ScriptFiles));
        registrar.extension_point::<FunctionLooks>();
        registrar.extension_point::<EffectLooks>();
        registrar.extension_point::<NameLooks>();
        registrar.extension_point::<LinkPresets>();
        registrar.extension_point::<ReadyBlocks>();
        actions::register(registrar);
        trial::register(registrar);
        looks::register(registrar);
    }
}

/// The scripts of protocols, among the files of the project.
struct ScriptFiles;

impl ScriptFiles {
    const ID: &str = "network.script";
}

impl AssetKind for ScriptFiles {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn label(&self) -> &'static str {
        "Protocols"
    }

    fn icon(&self) -> Icon {
        Icon::Script
    }

    fn extensions(&self, _: WorldView) -> Vec<String> {
        vec!["lua".to_owned()]
    }
}
