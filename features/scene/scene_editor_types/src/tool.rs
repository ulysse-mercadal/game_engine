use crate::Projection;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, PointerButton, Pos2, Response, Ui};
use editor_api::ui_kit::Icon;
use editor_api::{Commands, Looks, PanelContext, Selection, WorldView};
use engine_api::ecs::{Entity, Resource};
use engine_api::{Command, Extensions, ResourceMap};
use glam::Vec3;

engine_api::extension_point! {
    /// Tools of the view, in the toolbar.
    pub ViewTools("scene.view_tools"): dyn ViewTool
}

/// What the user holds in the view, such as "move objects".
pub trait ViewTool: Send + Sync {
    /// A stable name, prefixed by the plugin.
    fn id(&self) -> &'static str;

    /// What the user reads for the tool, in English.
    fn label(&self) -> &'static str;

    /// The icon of its button.
    fn icon(&self) -> Icon;

    /// Takes the tool, while the user does not write.
    fn key(&self) -> Option<Key>;

    /// The one with the smallest number comes first.
    fn order(&self) -> i32;

    /// The only [`Workspace`](editor_api::Workspace) that has it, by id. The user always holds
    /// it there. `None` for the tools of all those that do not have
    /// [their own](editor_api::Workspace::with_own_tools).
    fn workspace(&self) -> Option<&str> {
        None
    }

    /// Every key that the tool reads over the view now, except during a gesture. The view and the
    /// other tools leave them to it. A key must be there once.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the tool can read.
    fn keys(&self, ctx: &ToolView) -> Vec<ToolKey> {
        _ = ctx;
        Vec::new()
    }

    /// Whether the view must not turn or slide when the user drags with a button. It is asked when
    /// they press it.
    ///
    /// # Arguments
    ///
    /// * `button` - The one that is held.
    /// * `modifiers` - The keys that are held with it.
    /// * `session` - What the tool remembers.
    fn uses_drag(
        &self,
        button: PointerButton,
        modifiers: Modifiers,
        session: &ResourceMap,
    ) -> bool {
        _ = (button, modifiers, session);
        false
    }

    /// Whether the user is in the middle of something that needs the wheel, the keys and every
    /// button of the mouse. The view does not move meanwhile.
    ///
    /// # Arguments
    ///
    /// * `session` - What the editor remembers.
    fn is_busy(&self, session: &ResourceMap) -> bool {
        _ = session;
        false
    }

    /// Tells the passes that draw the image what the tool needs, in the settings of the view.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the tool can read.
    /// * `settings` - The settings, which get what it needs.
    fn view_settings(&self, ctx: &ToolView, settings: &mut ResourceMap) {
        _ = (ctx, settings);
    }

    /// Draws over the image and reacts to the mouse, at each frame where the user has the
    /// tool. Returns whether the mouse is for the tool: the view then selects nothing.
    ///
    /// What it has to remember goes in the session.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - What the tool can read and change.
    fn ui(&self, ui: &mut Ui, ctx: &mut ToolContext) -> bool;

    /// The commands that take back what the tool left on the screen with [`Commands::preview`]. Asked
    /// at each frame where the view has another tool, or none, or is not drawn: there is nothing to
    /// give once it is done.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    fn leave(&self, world: WorldView) -> Vec<Box<dyn Command>> {
        _ = world;
        Vec::new()
    }
}

/// The keys that show what is selected, over the view. A tool can take the first one.
pub const FOCUS: [Key; 2] = [Key::F, Key::Period];
/// The key that opens the list of the ways to draw, over the view.
pub const RENDER: Key = Key::Z;

/// A key that a tool reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolKey {
    pub shortcut: KeyboardShortcut,
    /// What it does, in English.
    pub label: &'static str,
}

impl ToolKey {
    /// A key that a tool reads.
    ///
    /// # Arguments
    ///
    /// * `modifiers` - The ones to hold.
    /// * `key` - The one to press.
    /// * `label` - What it does, in English.
    pub const fn new(modifiers: Modifiers, key: Key, label: &'static str) -> Self {
        Self {
            shortcut: KeyboardShortcut::new(modifiers, key),
            label,
        }
    }
}

/// What a tool can look at before the image is drawn.
pub struct ToolView<'a> {
    pub world: WorldView<'a>,
    pub selection: &'a Selection,
    pub session: &'a ResourceMap,
    pub extensions: &'a Extensions,
    pub looks: &'a Looks,
}

impl<'a> ToolView<'a> {
    /// What a panel can read.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The one of the panel.
    pub fn of(ctx: &'a PanelContext) -> Self {
        Self {
            world: ctx.world,
            selection: ctx.selection,
            session: ctx.session,
            extensions: ctx.extensions,
            looks: ctx.looks,
        }
    }
}

/// Everything a tool has access to.
pub struct ToolContext<'a> {
    pub world: WorldView<'a>,
    pub commands: &'a mut Commands,
    pub selection: &'a mut Selection,
    /// See [`PanelContext::session`](editor_api::PanelContext::session).
    pub session: &'a mut ResourceMap,
    /// See [`PanelContext::extensions`](editor_api::PanelContext::extensions).
    pub extensions: &'a Extensions,
    pub looks: &'a Looks,
    /// Where the points of the world are on the screen.
    pub projection: &'a Projection,
    /// The whole image. It can be clicked and dragged.
    pub view: &'a Response,
    /// Finds the closest object at a place of the screen. It goes through the whole scene.
    pub pick: &'a dyn Fn(Pos2) -> Option<Entity>,
    /// Finds the closest point of an object at a place of the screen, in the world. It goes through
    /// the whole scene too.
    pub surface: &'a dyn Fn(Pos2) -> Option<Vec3>,
}

impl ToolContext<'_> {
    /// The same, only to read.
    pub fn to_read(&self) -> ToolView<'_> {
        ToolView {
            world: self.world,
            selection: self.selection,
            session: self.session,
            extensions: self.extensions,
            looks: self.looks,
        }
    }
}

/// Id of the tool that only selects.
pub const SELECT: &str = "scene.select";

/// The axes that something moves, turns and grows along.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Axes {
    #[default]
    World,
    /// Of the object.
    Local,
    /// Y goes out of what is selected in a mesh. They are those of the object if it is an object.
    Normal,
    /// To the right of the screen, up and towards the user.
    View,
    /// Of the 3D cursor, which looks where the surface under it does.
    Cursor,
    /// Of the parent of the object, or of the world if it has none.
    Parent,
}

impl Axes {
    /// Every one, in the order of the list to choose from.
    pub const ALL: [Self; 6] = [
        Self::World,
        Self::Local,
        Self::Normal,
        Self::View,
        Self::Cursor,
        Self::Parent,
    ];

    /// Whether they can turn, unlike those of the world.
    pub fn is_local(self) -> bool {
        self != Self::World
    }
}

/// What the user chose for every tool. It is in the session.
#[derive(Resource, Clone, Debug, PartialEq)]
#[resource(id = "scene.tool_settings")]
pub struct ToolSettings {
    /// Id of the current tool.
    pub tool: String,
    /// The axes that the handles and the keys X, Y and Z follow.
    pub axes: Axes,
    /// Whether changes go step by step.
    pub is_snapping: bool,
    /// Whether the axes of a scale written in a panel keep their proportions.
    pub links_scale: bool,
    pub snap: Snap,
}

/// The size of the steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snap {
    pub distance: f32,
    /// In degrees.
    pub angle: f32,
    pub scale: f32,
}

impl Default for ToolSettings {
    fn default() -> Self {
        Self {
            tool: SELECT.to_owned(),
            axes: Axes::World,
            is_snapping: false,
            links_scale: false,
            snap: Snap {
                distance: 0.25,
                angle: 15.0,
                scale: 0.1,
            },
        }
    }
}

impl ToolSettings {
    /// The steps to follow, if any.
    pub fn steps(&self) -> Option<Snap> {
        self.is_snapping.then_some(self.snap)
    }
}
