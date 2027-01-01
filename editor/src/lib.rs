//! The editor, without its window: a world, and the panels that show it.

mod action_run;
mod actions;
mod assistant;
mod bars;
mod bridge;
mod dialogs;
mod disk;
mod dock;
mod editor;
mod file_picker;
mod game;
mod game_input;
mod guard;
mod history;
mod keypad;
mod libraries;
mod menus;
mod messages;
#[cfg(target_os = "macos")]
mod native_menu;
mod panel_frame;
mod panels;
mod party;
mod preferences;
mod project_files;
mod saved_files;
mod scenes;
mod thumbnails;
mod views;
mod window;
mod workspaces;

pub use editor::Editor;
pub use history::History;
pub use libraries::Libraries;
pub use panels::Panels;
pub use preferences::Preferences;
pub use project::{Project, ProjectError, Settings};
pub use window::run;
pub use workspaces::Workspaces;
