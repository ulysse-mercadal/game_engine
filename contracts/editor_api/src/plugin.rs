use crate::{Action, ActionLook, ComponentLook, Panel, RegisteredAction, Workspace};
use engine_api::ecs::Definition;
use engine_api::{ExtensionPoint, Extensions, Manifest};
use std::sync::Arc;
use ui_kit::Language;

/// The visible half of a feature.
pub trait EditorPlugin: Send + Sync {
    /// Its dependencies are logic plugins. The panels are only shown while they run.
    fn manifest(&self) -> Manifest;

    /// Declares everything that the plugin brings. It may be called several times, and must
    /// not have any other effect.
    ///
    /// # Arguments
    ///
    /// * `registrar` - What takes the declarations.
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
    pub workspaces: Vec<Workspace>,
    pub looks: Vec<ComponentLook>,
    pub actions: Vec<Arc<dyn RegisteredAction>>,
    /// Extension points that it fills or reads.
    pub definitions: Vec<Definition>,
    pub extensions: Vec<Provide>,
    /// See [`EditorRegistrar::texts`].
    pub texts: Vec<(Language, &'static str)>,
}

pub struct RegisteredPanel {
    pub id: &'static str,
    /// `None` if it is only in the workspaces that name it.
    pub place: Option<Place>,
    pub panel: Box<dyn Panel>,
}

/// A part of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Left,
    Center,
    Right,
    Bottom,
    /// On the right of the panel with this id, or on the right of the window without it.
    Beside(&'static str),
    /// Below the panel with this id, or at the bottom of the window without it.
    Below(&'static str),
}

impl EditorRegistrar {
    /// Gives what the user reads in a language: what the plugin translates with
    /// [`ui_kit::tr`], and the names that it registers. Those are in English, and the
    /// editor translates them.
    ///
    /// # Arguments
    ///
    /// * `language` - The language.
    /// * `file` - The texts, as [`ui_kit::add_texts`] wants them.
    pub fn texts(&mut self, language: Language, file: &'static str) {
        self.registration.texts.push((language, file));
    }

    /// Adds a panel to the workspaces that have the common ones, such as the one of the
    /// scene. Others can name it.
    ///
    /// # Arguments
    ///
    /// * `id` - A stable name, prefixed by the plugin. The layout of the window is saved with it.
    /// * `place` - Where it is at first.
    /// * `panel` - The panel.
    pub fn panel(&mut self, id: &'static str, place: Place, panel: impl Panel + 'static) {
        self.add_panel(id, Some(place), panel);
    }

    /// Adds a panel that is only in the workspaces that name it. The user can open it in the
    /// others.
    ///
    /// # Arguments
    ///
    /// * `id` - A stable name, prefixed by the plugin. The layout of the window is saved with it.
    /// * `panel` - The panel.
    pub fn workspace_panel(&mut self, id: &'static str, panel: impl Panel + 'static) {
        self.add_panel(id, None, panel);
    }

    /// Adds a panel.
    ///
    /// # Arguments
    ///
    /// * `id` - A stable name, prefixed by the plugin. The layout of the window is saved with it.
    /// * `place` - Where it is in the workspaces that have the common panels. `None` if it
    ///   is only in those that name it.
    /// * `panel` - The panel.
    fn add_panel(&mut self, id: &'static str, place: Option<Place>, panel: impl Panel + 'static) {
        let panel = Box::new(panel);
        let panels = &mut self.registration.panels;
        panels.push(RegisteredPanel { id, place, panel });
    }

    /// Adds a tab at the top of the window, with panels arranged for a task.
    ///
    /// # Arguments
    ///
    /// * `workspace` - The tab.
    pub fn workspace(&mut self, workspace: Workspace) {
        self.registration.workspaces.push(workspace);
    }

    /// Tells how to show a component. The first look that an entity has gives its icon.
    ///
    /// # Arguments
    ///
    /// * `look` - How to show it.
    pub fn component(&mut self, look: ComponentLook) {
        self.registration.looks.push(look);
    }

    /// Adds something that the user and an AI can do, with its lines in the menu "Scene".
    ///
    /// # Arguments
    ///
    /// * `look` - The action, and how to show it.
    pub fn action<A: Action>(&mut self, look: ActionLook<A>) {
        self.registration.actions.push(Arc::new(look));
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
    ///
    /// # Arguments
    ///
    /// * `item` - The item.
    pub fn provide<P: ExtensionPoint>(&mut self, item: Box<P::Item>) {
        self.extension_point::<P>();
        let provide: Provide = Box::new(|extensions, plugin| {
            extensions.provide::<P>(plugin, item);
        });
        self.registration.extensions.push(provide);
    }
}

impl EditorRegistration {
    /// Everything that a plugin declares.
    ///
    /// # Arguments
    ///
    /// * `plugin` - The plugin.
    pub fn of(plugin: &dyn EditorPlugin) -> Self {
        let mut registrar = EditorRegistrar::default();
        plugin.register(&mut registrar);
        registrar.registration
    }
}
