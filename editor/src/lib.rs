//! The editor, without its window: a world, and the panels that show it.

mod editor;
mod history;
mod layout;
mod libraries;
mod menu;
mod messages;
mod panels;
mod project;
mod views;
mod window;

pub use editor::Editor;
pub use history::History;
pub use layout::Layout;
pub use libraries::Libraries;
pub use messages::{Message, Messages};
pub use panels::Panels;
pub use project::{Project, ProjectError, Settings};
pub use window::run;
