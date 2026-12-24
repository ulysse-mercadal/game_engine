//! Opens the editor: `editor [--backend vulkan] [--check] [project folder]`.

use editor::{Editor, Libraries, Project};
use render_api::wgpu::Backends;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: editor [--backend vulkan|metal|dx12|gl] [--check] [project folder]";
/// Opened when no other project is given.
const DEFAULT_PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets");

struct Arguments {
    project: PathBuf,
    backends: Backends,
    /// Only loads the project, without a window.
    check: bool,
}

fn main() -> ExitCode {
    let result = parse(std::env::args().skip(1)).and_then(start);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Arguments, Box<dyn Error>> {
    let mut parsed = Arguments {
        project: DEFAULT_PROJECT.into(),
        backends: Backends::PRIMARY | Backends::GL,
        check: false,
    };
    while let Some(argument) = arguments.next() {
        match &*argument {
            "--check" => parsed.check = true,
            "--backend" => {
                let names = arguments.next().ok_or(USAGE)?;
                parsed.backends = Backends::from_comma_list(&names);
                if parsed.backends.is_empty() {
                    return Err(USAGE.into());
                }
            }
            option if option.starts_with('-') => return Err(USAGE.into()),
            folder => parsed.project = folder.into(),
        }
    }
    Ok(parsed)
}

fn start(arguments: Arguments) -> Result<(), Box<dyn Error>> {
    let project = Project::open(arguments.project)?;
    let program = std::env::current_exe()?;
    let libraries = program.parent().ok_or("the program is not in a folder")?;
    match arguments.check {
        true => check(&project, libraries),
        false => Ok(editor::run(project, libraries, arguments.backends)?),
    }
}

/// Fails if there is anything to tell the user.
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
