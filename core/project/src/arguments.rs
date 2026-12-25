use render_api::wgpu::Backends;
use std::path::PathBuf;

/// Opened when no other project is given.
const DEFAULT_PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");

/// What is asked on the command line to a program that opens a project.
#[derive(Clone, Debug, PartialEq)]
pub struct Arguments {
    pub project: PathBuf,
    /// Graphics APIs to choose from.
    pub backends: Backends,
    /// Only loads the project, without a window.
    pub check: bool,
}

impl Arguments {
    /// `arguments` starts with the name of the program. The error tells how to use it.
    pub fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Self, String> {
        let program = arguments.next().unwrap_or_default();
        let usage = || {
            format!("usage: {program} [--backend vulkan|metal|dx12|gl] [--check] [project folder]")
        };
        let mut parsed = Self {
            project: DEFAULT_PROJECT.into(),
            backends: Backends::PRIMARY | Backends::GL,
            check: false,
        };
        while let Some(argument) = arguments.next() {
            match &*argument {
                "--check" => parsed.check = true,
                "--backend" => {
                    let names = arguments.next().ok_or_else(usage)?;
                    parsed.backends = Backends::from_comma_list(&names);
                    if parsed.backends.is_empty() {
                        return Err(usage());
                    }
                }
                option if option.starts_with('-') => return Err(usage()),
                folder => parsed.project = folder.into(),
            }
        }
        Ok(parsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Arguments, String> {
        Arguments::parse(line.split(' ').map(str::to_owned))
    }

    #[test]
    fn options_and_the_folder_come_in_any_order() {
        let expected = Arguments {
            project: "games/one".into(),
            backends: Backends::GL,
            check: true,
        };
        let parsed = parse("player games/one --backend gl --check");
        assert_eq!(parsed.as_ref(), Ok(&expected));
        assert_eq!(parse("player --check --backend gl games/one"), parsed);
    }

    #[test]
    fn a_mistake_is_told() {
        for line in [
            "player --chek",
            "player --backend",
            "player --backend opengl9",
        ] {
            assert!(parse(line).unwrap_err().starts_with("usage: player"));
        }
    }
}
