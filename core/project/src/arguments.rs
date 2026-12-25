use engine_api::Launch;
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
    /// With whom to play.
    pub launch: Launch,
}

impl Arguments {
    /// Reads the command line of a program.
    ///
    /// # Arguments
    ///
    /// * `arguments` - The arguments, starting with the name of the program.
    ///
    /// # Errors
    ///
    /// Tells how to use the program, if an argument is wrong.
    pub fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Self, String> {
        let program = arguments.next().unwrap_or_default();
        let usage = || {
            format!(
                "usage: {program} [--backend vulkan|metal|dx12|gl] [--check] \
                 [--host address | --join address] [project folder]"
            )
        };
        let mut parsed = Self {
            project: DEFAULT_PROJECT.into(),
            backends: Backends::PRIMARY | Backends::GL,
            check: false,
            launch: Launch::Alone,
        };
        while let Some(argument) = arguments.next() {
            match &*argument {
                "--check" => parsed.check = true,
                "--host" => parsed.launch = Launch::Host(arguments.next().ok_or_else(usage)?),
                "--join" => parsed.launch = Launch::Join(arguments.next().ok_or_else(usage)?),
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

    /// Reads a command line written as one text.
    ///
    /// # Arguments
    ///
    /// * `line` - The text.
    fn parse(line: &str) -> Result<Arguments, String> {
        Arguments::parse(line.split(' ').map(str::to_owned))
    }

    #[test]
    fn options_and_the_folder_come_in_any_order() {
        let expected = Arguments {
            project: "games/one".into(),
            backends: Backends::GL,
            check: true,
            launch: Launch::Join("10.0.0.2:7777".into()),
        };
        let parsed = parse("player games/one --backend gl --check --join 10.0.0.2:7777");
        assert_eq!(parsed.as_ref(), Ok(&expected));
        assert_eq!(
            parse("player --join 10.0.0.2:7777 --check --backend gl games/one"),
            parsed
        );
    }

    #[test]
    fn a_mistake_is_told() {
        for line in [
            "player --chek",
            "player --backend",
            "player --host",
            "player --backend opengl9",
        ] {
            assert!(parse(line).unwrap_err().starts_with("usage: player"));
        }
    }
}
