//! Plugins of the editor that complete others.

use crate::window::*;
use editor_api::egui::Ui;
use editor_api::egui::accesskit::Role;
use editor_api::ui_kit::Button;
use editor_api::{ActionContext, EditorPlugin, EditorRegistrar, ToolbarPart, ToolbarParts};
use egui_kittest::kittest::Queryable;
use engine::PluginError;
use engine_api::Manifest;

type Register = fn(&mut EditorRegistrar);

struct Extending(&'static str, Register);

impl EditorPlugin for Extending {
    fn manifest(&self) -> Manifest {
        Manifest::new(self.0, "1.0.0").depends_on("test.logic")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        (self.1)(registrar);
    }
}

struct Bell;

impl ToolbarPart for Bell {
    fn order(&self) -> i32 {
        100
    }

    fn ui(&self, ui: &mut Ui, _: &mut ActionContext) {
        assert!(!Button::new("Ring").show(ui).clicked(), "too loud");
    }
}

fn has_bell(window: &Window) -> bool {
    let bell = window.query_by_role_and_label(Role::Button, "Ring");
    bell.is_some()
}

#[test]
fn an_extension_is_there_while_what_it_needs_runs() {
    let mut window = open();
    let bell = Extending("test.bell", |registrar| {
        registrar.provide::<ToolbarParts>(Box::new(Bell));
    });
    let editor = window.state_mut();
    editor.install(Vec::new(), vec![Box::new(bell)]).unwrap();
    window.run_steps(2);
    assert!(!has_bell(&window));
    let editor = window.state_mut();
    editor
        .install(vec![Box::new(TestPlugin)], Vec::new())
        .unwrap();
    window.run_steps(2);
    assert!(has_bell(&window));

    click(&mut window, "Ring");
    assert!(!has_bell(&window));
    let messages: Vec<_> = window.state().messages().iter().collect();
    assert_eq!(messages.len(), 1);
    assert!(
        messages[0]
            .text
            .contains("test.bell s'est arrêté : too loud")
    );
}

/// The same extension point, compiled twice.
mod old {
    engine_api::extension_point! {
        pub Sounds("test.sounds"): u32
    }
}

mod new {
    engine_api::extension_point! {
        pub Sounds("test.sounds"): u32
    }
}

#[test]
fn extensions_built_against_different_versions_are_refused() {
    let mut window = open();
    let owner = Extending("test.owner", |registrar| {
        registrar.extension_point::<new::Sounds>();
    });
    let outdated = Extending("test.outdated", |registrar| {
        registrar.provide::<old::Sounds>(Box::new(3));
    });
    let editor = window.state_mut();
    editor.install(Vec::new(), vec![Box::new(owner)]).unwrap();
    let refused = editor.install(Vec::new(), vec![Box::new(outdated)]);
    let expected = PluginError::Mismatch {
        definition: "test.sounds",
        plugins: ["test.owner", "test.outdated"],
    };
    assert_eq!(refused, Err(expected));
}
