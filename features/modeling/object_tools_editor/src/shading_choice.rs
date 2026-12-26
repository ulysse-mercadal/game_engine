//! The choice of how light goes over objects, at the top of the lists of the view.

use crate::shade::{ShadeObjects, Shading};
use edit_mesh_types::{EditableMesh, StoredMesh};
use editor_api::egui::Ui;
use editor_api::ui_kit::{Entry, tr};
use editor_api::{EditorRegistrar, PanelContext};
use engine_api::Assets;
use modeling_editor_types::{MenuHead, MenuHeads, OperationMenu, menus};

/// Adds it.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    for menu in [&menus::OBJECT, &menus::MESH] {
        registrar.provide::<MenuHeads>(Box::new(ShadingChoice(menu)));
    }
}

/// The choices, in the order of the list.
const CHOICES: [(&str, Shading); 3] = [
    ("Flat faces", Shading::Flat),
    ("Smooth by angle", Shading::SmoothByAngle),
    ("Smooth everywhere", Shading::Smooth),
];

/// The choice of how light goes over the selected objects, at the top of a list. It shows the one of the last object.
struct ShadingChoice(&'static OperationMenu);

impl MenuHead for ShadingChoice {
    fn menu(&self) -> &'static OperationMenu {
        self.0
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        let main = ctx.selection.main();
        let Some(path) = main.and_then(|main| ctx.world.get::<EditableMesh>(main)) else {
            return;
        };
        let assets = ctx.world.resource::<Assets>();
        let mesh = assets.and_then(|assets| assets.get::<StoredMesh>(&path.path).cloned());
        let current = mesh.and_then(|mesh| Shading::of(&mesh.0));
        Entry::title(ui, tr("Shade"));
        for (label, shading) in CHOICES {
            let entry = Entry::new(tr(label)).checked(current == Some(shading));
            if entry.show(ui).clicked() {
                ctx.commands.act(&ShadeObjects {
                    shading,
                    ..ShadeObjects::default()
                });
            }
        }
    }
}
