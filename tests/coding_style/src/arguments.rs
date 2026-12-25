use syn::visit::Visit;
use syn::{FnArg, PatIdent, Signature};

/// Names of the arguments of a function, without `self`. An unused one is named without
/// the underscore in front of it.
///
/// # Arguments
///
/// * `signature` - Declaration of the function.
pub fn declared(signature: &Signature) -> Vec<String> {
    let mut names = Names::default();
    for argument in &signature.inputs {
        if let FnArg::Typed(argument) = argument {
            names.visit_pat(&argument.pat);
        }
    }
    names.found
}

/// Collects the names that a pattern gives, such as the one in `Read(time)`.
#[derive(Default)]
struct Names {
    found: Vec<String>,
}

impl<'ast> Visit<'ast> for Names {
    fn visit_pat_ident(&mut self, name: &'ast PatIdent) {
        let name = name.ident.to_string();
        let name = name.trim_start_matches("r#").trim_start_matches('_');
        self.found.push(name.to_string());
    }
}

/// Names listed in a section, one per item such as ``* `name` - Meaning.``
///
/// # Arguments
///
/// * `section` - Lines of the section, without its title.
pub fn documented(section: &[String]) -> Vec<String> {
    let items = section.iter().filter_map(|line| line.strip_prefix("* `"));
    items
        .filter_map(|item| item.split_once("` - "))
        .filter(|(_, meaning)| !meaning.trim().is_empty())
        .map(|(name, _)| name.to_string())
        .collect()
}
