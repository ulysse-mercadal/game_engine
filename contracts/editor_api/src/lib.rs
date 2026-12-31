//! Contract between the editor and the plugins that add panels to it.
//!
//! A panel sees the world but cannot change it. It sends [`Command`]s instead, which is
//! why everything can be undone. It draws with the egui exported here, never with its
//! own, and with the controls of [`ui_kit`], so that every panel looks the same.
//!
//! [`Command`]: engine_api::Command

mod action;
mod action_look;
mod check;
mod commands;
mod entry;
mod files;
mod follow;
mod footer;
mod keypad;
mod look;
mod message;
mod panel;
mod party;
mod plugin;
mod registered_action;
mod saving;
mod scroll;
mod selection;
mod shortcut;
mod stats;
mod thumbnails;
mod toolbar;
mod view;
mod workspace;
mod world;

pub use action::{Action, ActionContext, ActionError, ActionKind, ActionSettings, Prepared};
pub use action_look::{ActionEntry, ActionLine, ActionLook};
pub use check::{check_changes, check_values};
pub use commands::{ActionRequest, Commands, HeldShortcuts, Request};
pub use egui;
pub use engine_api;
pub use entry::{BUILD_ID, symbol};
pub use files::{DraggedFile, FilePicker, FileQuestion};
pub use follow::{ChangeFollower, ChangeFollowers, Follow, Previewer, Previewers, UserChange};
pub use footer::{FooterPart, FooterParts};
pub use keypad::KeypadKey;
pub use look::{ComponentLook, FieldGroup, FieldKind, FieldLook, GroupKind, Looks, Outline};
pub use message::{Level, Message, Messages};
pub use panel::{GameState, Panel, PanelContext};
pub use party::{Party, PartyGame, PartyMember, PartyRequest};
pub use plugin::{
    EditorPlugin, EditorRegistrar, EditorRegistration, Place, Provide, RegisteredPanel,
};
pub use registered_action::{ActionInput, RegisteredAction};
pub use render_api::{FrameStats, Lens, PassTime, Viewpoint};
pub use saving::{SavedFile, SavedFiles, SavesFiles};
pub use scroll::{Scroll, Scrolled};
pub use selection::Selection;
pub use shortcut::{is_shortcut_pressed, set_busy};
pub use stats::{CountLabel, CountLabels, Stats, ViewStats};
pub use thumbnails::{Drawing, Thumbnail, Thumbnails};
pub use toolbar::{ToolbarPart, ToolbarParts};
pub use ui_kit;
pub use view::{PlayerView, PrepareStage, StageRequest, View, ViewRequest};
pub use workspace::{PlacedPanel, Size, Workspace, WorkspaceGroup};
pub use world::WorldView;

/// What the user reads from here in French, as [`ui_kit::add_texts`] wants it.
pub const FRENCH: &str = include_str!("../texts/fr.json");
