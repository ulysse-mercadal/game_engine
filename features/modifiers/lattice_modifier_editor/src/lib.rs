//! Shows the settings of the modifier "Soft cage".

mod add;
mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{
    ModifierLook, ModifierLooks, OperationEntry, OperationLook, OperationLooks, group_field, menus,
};

const COMPONENT: &str = "modifier.lattice";

#[derive(Default)]
struct LatticeEditor;

export_editor_plugin!(LatticeEditor);

impl EditorPlugin for LatticeEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("lattice_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("lattice_modifier")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.component(look());
        registrar.provide::<ModifierLooks>(Box::new(ModifierLook {
            component: COMPONENT,
            group: ModifierLook::DEFORM,
            lesson: Some(lesson::LESSON),
        }));
        registrar.provide::<OperationLooks>(Box::new(make_cage()));
        add::register(registrar);
    }
}

/// How the settings are shown.
fn look() -> ComponentLook {
    let curve = FieldLook::new("curve", "Curve").variants(&[
        ("Soft", "Soft curve"),
        ("Precise", "Through the points"),
        ("Straight", "Straight lines"),
    ]);
    let strength = FieldLook::new("strength", "Strength").limits(0.0, 1.0);
    ComponentLook::new(COMPONENT, Icon::ModifierLattice)
        .named("Soft cage")
        .added_elsewhere()
        .field(FieldLook::new("cage", "Cage"))
        .field(curve)
        .field(strength.decimals(2))
        .field(group_field())
        .main(&["cage"])
}

/// How the operation that makes a cage is shown.
fn make_cage() -> OperationLook {
    let count = |name, label| FieldLook::new(name, label).limits(2.0, 32.0);
    OperationLook::new(add::MAKE_CAGE)
        .field(count("columns", "Points along X"))
        .field(count("rows", "Points along Y"))
        .field(count("layers", "Points along Z"))
        .entry(
            OperationEntry::new("Cage", &menus::ADD)
                .icon(Icon::Cage)
                .for_objects(),
        )
}
