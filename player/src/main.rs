//! Runs a game without the editor: `player [--backend vulkan] [--check]
//! [--host address | --join address] [project folder]`.

mod game;
mod keys;
mod screen;
mod window;

use game::Game;
use project::{Arguments, Project};
use std::error::Error;
use std::process::ExitCode;
use std::time::Duration;

/// How many frames `--check` runs, enough for the models to appear.
const CHECKED_FRAMES: u32 = 10;

fn main() -> ExitCode {
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn start() -> Result<(), Box<dyn Error>> {
    let arguments = Arguments::parse(std::env::args_os())?;
    let project = Project::open_or_default(arguments.project)?;
    let program = std::env::current_exe()?;
    let libraries = program.parent().ok_or("the program is not in a folder")?;
    let mut game = Game::load(project, libraries)?;
    game.engine.world_mut().insert_resource(arguments.launch);
    match arguments.check {
        true => check(game),
        false => window::run(game, arguments.backends),
    }
}

/// Runs some frames without a window. Fails if there is anything to tell.
///
/// # Arguments
///
/// * `game` - The game.
fn check(mut game: Game) -> Result<(), Box<dyn Error>> {
    game.project.pipeline()?;
    let frames = (0..CHECKED_FRAMES).map(|_| game.update(Duration::from_millis(16)));
    let problems: Vec<_> = frames.flatten().collect();
    match problems.is_empty() {
        true => Ok(()),
        false => Err(problems.join("\n").into()),
    }
}
