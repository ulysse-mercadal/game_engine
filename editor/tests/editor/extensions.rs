//! Plugins of the editor that complete others.

use crate::window::*;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Ui, pos2, vec2};
use editor_api::ui_kit::{Button, Icon};
use editor_api::{
    ActionContext, EditorPlugin, EditorRegistrar, Panel, PanelContext, Place, ToolbarPart,
    ToolbarParts,
};
use egui_kittest::kittest::Queryable;
use engine::PluginError;
use engine_api::{Manifest, SetComponent};
use glam::Vec3;
use scene_types::{Hidden, Transform};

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

/// Whether the button that a plugin adds is there.
///
/// # Arguments
///
/// * `window` - The window.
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

/// Shows the lamp somewhere else with H, which is also a key of the menus.
struct Previewer;

const PREVIEW: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::H);

impl Panel for Previewer {
    fn title(&self) -> &str {
        "Previewer"
    }

    fn icon(&self) -> Icon {
        Icon::Plugin
    }

    fn shortcuts(&self) -> Vec<KeyboardShortcut> {
        vec![PREVIEW]
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        if ui.input_mut(|input| input.consume_shortcut(&PREVIEW)) {
            let lamp = ctx.selection.main().expect("the lamp is selected");
            let place = Transform::at(Vec3::splat(7.0));
            ctx.commands.preview(SetComponent::new(lamp, &place));
        }
    }
}

/// A preview is not a change, so there is nothing to undo.
///
/// Over the scene, the key is for the menu.
#[test]
fn a_panel_takes_the_keys_under_the_mouse_and_shows_previews() {
    let mut window = open();
    let previewer = Extending("test.previewer", |registrar| {
        registrar.panel("test.previewer", Place::Left, Previewer);
    });
    let editor = window.state_mut();
    let plugins = editor.install(vec![Box::new(TestPlugin)], vec![Box::new(previewer)]);
    plugins.unwrap();
    window.run_steps(2);
    click(&mut window, "Lamp");
    open_tab(&mut window, "Previewer");
    let lamp = find(window.state().world(), "Lamp");
    let is_hidden = |window: &Window| window.state().world().has::<Hidden>(lamp);
    let place = |window: &Window| {
        window
            .state()
            .world()
            .get::<Transform>(lamp)
            .unwrap()
            .translation
    };
    let before = place(&window);

    let tab = window.get_by_role_and_label(Role::Tab, "Previewer").rect();
    window.hover_at(tab.center() + vec2(0.0, 150.0));
    press(&mut window, Modifiers::NONE, Key::H);
    assert!(!is_hidden(&window));
    assert_eq!(place(&window), Vec3::splat(7.0));
    undo(&mut window);
    assert_eq!(place(&window), Vec3::splat(7.0));
    assert_ne!(place(&window), before);

    window.hover_at(pos2(695.0, 397.0));
    press(&mut window, Modifiers::NONE, Key::H);
    assert!(is_hidden(&window));
    no_message(&window);
}
