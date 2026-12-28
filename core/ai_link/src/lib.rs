//! Lets an AI use the editor, with the Model Context Protocol.
//!
//! The AI starts the program `engine-mcp` and speaks with it. The program finds the editor
//! with a file that only the user can read, and gives it each [`Call`]. It lives longer than
//! the editor, which can be closed and built again meanwhile.

mod call;
mod client;
mod host;
mod listened;
mod mcp;
mod place;
mod wire;

pub use call::{
    ActionCall, ActionName, Button, Call, Change, GameAction, Modifier, OnUnsaved, Target, Tool,
    tools,
};
pub use client::Client;
pub use host::{Host, Job};
pub use mcp::serve;
pub use place::{Place, is_in_flatpak};
pub use wire::{Content, Reply};
