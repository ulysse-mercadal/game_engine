use crate::{Action, ComponentLook, Panel};
use engine_api::Manifest;

/// The visible half of a feature.
pub trait EditorPlugin: Send + Sync {
    /// Its dependencies are logic plugins. The panels are only shown while they run.
    fn manifest(&self) -> Manifest;

    /// Declares the panels, and how to show components. It may be called several times, and must not have any
    /// other effect.
    fn register(&self, registrar: &mut EditorRegistrar);
}

/// Collects what a plugin brings to the editor.
#[derive(Default)]
pub struct EditorRegistrar {
    panels: Vec<RegisteredPanel>,
    looks: Vec<ComponentLook>,
    actions: Vec<Action>,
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
        self.panels.push(RegisteredPanel {
            id,
            place,
            panel: Box::new(panel),
        });
    }

    /// Tells how to show a component. The first look that an entity has gives its icon.
    pub fn component(&mut self, look: ComponentLook) {
        self.looks.push(look);
    }

    /// Adds a line to the menu "Scène".
    pub fn action(&mut self, action: Action) {
        self.actions.push(action);
    }

    /// Everything that was declared, for the editor.
    pub fn into_parts(self) -> (Vec<RegisteredPanel>, Vec<ComponentLook>, Vec<Action>) {
        (self.panels, self.looks, self.actions)
    }
}
