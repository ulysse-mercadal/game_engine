//! Opens the editor: `editor [--backend vulkan] [--check] [project folder]`.

use editor::{Editor, Libraries};
use engine_api::Launch;
use project::{Arguments, Project};
use std::error::Error;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let result = start();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn start() -> Result<(), Box<dyn Error>> {
    let arguments = Arguments::parse(std::env::args_os())?;
    if arguments.launch != Launch::Alone {
        return Err("use `player` to play with others, or the workspace `Network`".into());
    }
    let project = Project::open_or_default(arguments.project)?;
    let program = std::env::current_exe()?;
    let libraries = program.parent().ok_or("the program is not in a folder")?;
    match arguments.check {
        true => check(&project, libraries),
        false => Ok(editor::run(project, libraries, arguments.backends)?),
    }
}

/// Opens a project without a window, to find what is wrong in it. Fails if there is
/// anything to tell the user, even a simple message.
///
/// # Arguments
///
/// * `project` - The project.
/// * `libraries` - Where its plugins are.
fn check(project: &Project, libraries: &Path) -> Result<(), Box<dyn Error>> {
    let mut editor = Editor::new(project);
    Libraries::load(libraries, project, &mut editor)?;
    let messages = editor.messages().iter().map(|message| message.text.clone());
    let mut problems: Vec<_> = messages.collect();
    let scene = editor.open_scene(&project.settings.scene);
    let results = [project.pipeline().map(drop), scene];
    let errors = results.into_iter().filter_map(Result::err);
    problems.extend(errors.map(|error| error.to_string()));
    match problems.is_empty() {
        true => Ok(()),
        false => Err(problems.join("\n").into()),
    }
}
