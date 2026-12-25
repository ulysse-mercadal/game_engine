//! Checks the rules of `CODING_STYLE.md` that a program can check.

mod arguments;
mod comments;
mod functions;
mod nesting;
pub mod repository;
mod sections;
mod shaders;

use proc_macro2::TokenStream;
use std::fmt;
use std::str::FromStr;

pub use shaders::check as check_shader;

/// A place that breaks a rule.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Problem {
    /// Line in the file, from 1.
    pub line: usize,
    /// What to change there.
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.line, self.message)
    }
}

/// Finds what breaks the rules in a Rust file, from top to bottom.
///
/// # Arguments
///
/// * `source` - Content of a Rust file.
///
/// # Errors
///
/// Fails if the file is not valid Rust.
pub fn check(source: &str) -> Result<Vec<Problem>, syn::Error> {
    let source = source.replace("\r\n", "\n");
    let file = syn::parse_file(&source)?;
    let mut problems = comments::check(&source, TokenStream::from_str(&source)?);
    for function in functions::all(&file) {
        problems.extend(sections::check(&function));
        problems.extend(nesting::check(&function));
    }
    problems.sort();
    Ok(problems)
}
