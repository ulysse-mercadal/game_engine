//! Contract between the editor and the plugins that add panels to it.
//!
//! A panel sees the world but cannot change it. It sends [`Command`]s instead, which is
//! why everything can be undone. It draws with the egui exported here, never with its
//! own.
//!
//! [`Command`]: engine_api::Command

mod commands;
mod entry;
mod panel;
mod plugin;
mod view;
mod world;

pub use commands::{Commands, Request};
pub use egui;
pub use engine_api;
pub use entry::{BUILD_ID, symbol};
pub use panel::{Panel, PanelContext, Selection, Stats};
pub use plugin::{EditorPlugin, EditorRegistrar, Place, RegisteredPanel};
pub use render_api::Viewpoint;
pub use view::{View, ViewRequest};
pub use world::WorldView;
