use crate::{Action, ComponentLook, Panel};
use engine_api::ecs::Definition;
use engine_api::{ExtensionPoint, Extensions, Manifest};

/// The visible half of a feature.
pub trait EditorPlugin: Send + Sync {
    /// Its dependencies are logic plugins. The panels are only shown while they run.
    fn manifest(&self) -> Manifest;

    /// Declares everything that the plugin brings. It may be called several times, and must
    /// not have any other effect.
    fn register(&self, registrar: &mut EditorRegistrar);
}

/// Collects what a plugin brings to the editor.
#[derive(Default)]
pub struct EditorRegistrar {
    registration: EditorRegistration,
}

/// Plugs an item in, for the plugin with this id.
pub type Provide = Box<dyn FnOnce(&mut Extensions, &'static str)>;

/// Everything that a plugin declared, for the editor.
#[derive(Default)]
pub struct EditorRegistration {
    pub panels: Vec<RegisteredPanel>,
    pub looks: Vec<ComponentLook>,
    pub actions: Vec<Action>,
    /// Extension points that it fills or reads.
    pub definitions: Vec<Definition>,
    pub extensions: Vec<Provide>,
}

pub struct RegisteredPanel {
    pub id: &'static str,
    pub place: Place,
    pub panel: Box<dyn Panel>,
}

/// Where a panel is until the user moves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Left,
    Center,
    Right,
    Bottom,
}

impl EditorRegistrar {
    /// `id` is a stable name, prefixed by the plugin. The layout of the window is saved
    /// with it.
    pub fn panel(&mut self, id: &'static str, place: Place, panel: impl Panel + 'static) {
        self.registration.panels.push(RegisteredPanel {
            id,
            place,
            panel: Box::new(panel),
        });
    }

    /// Tells how to show a component. The first look that an entity has gives its icon.
    pub fn component(&mut self, look: ComponentLook) {
        self.registration.looks.push(look);
    }

    /// Adds a line to the menu "Scène".
    pub fn action(&mut self, action: Action) {
        self.registration.actions.push(action);
    }

    /// Declares an extension point that the panels of the plugin read, usually its own.
    pub fn extension_point<P: ExtensionPoint>(&mut self) {
        let definition = P::definition();
        let known = &mut self.registration.definitions;
        if !known.contains(&definition) {
            known.push(definition);
        }
    }

    /// Plugs an item into the extension point of another plugin of the editor, or of the
    /// editor itself such as [`ToolbarParts`](crate::ToolbarParts). It is only there
    /// while the dependencies of the plugin run.
    pub fn provide<P: ExtensionPoint>(&mut self, item: Box<P::Item>) {
        self.extension_point::<P>();
        let provide: Provide = Box::new(|extensions, plugin| {
            extensions.provide::<P>(plugin, item);
        });
        self.registration.extensions.push(provide);
    }
}

impl EditorRegistration {
    pub fn of(plugin: &dyn EditorPlugin) -> Self {
        let mut registrar = EditorRegistrar::default();
        plugin.register(&mut registrar);
        registrar.registration
    }
}
