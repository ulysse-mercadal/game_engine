use crate::functions::Function;
use crate::{Problem, arguments};
use syn::{Attribute, Expr, ExprLit, Lit, Meta, ReturnType, Type};

/// Checks that a function says what it does, what it takes and how it fails.
///
/// # Arguments
///
/// * `function` - The function to check.
pub fn check(function: &Function<'_>) -> Vec<Problem> {
    if function.is_inherited {
        return Vec::new();
    }
    let documentation = documentation(function.attributes);
    let declared = arguments::declared(function.signature);
    let mut missing = Vec::new();
    if !has_summary(&documentation) && (function.is_public || !declared.is_empty()) {
        missing.push("says nothing about what it does".to_string());
    }
    let documented = arguments::documented(section(&documentation, "# Arguments"));
    if documented != declared {
        missing.push(difference(&declared, &documented));
    }
    if function.is_public && can_fail(function) && section(&documentation, "# Errors").is_empty() {
        missing.push("needs a section `# Errors`".to_string());
    }
    let name = &function.signature.ident;
    let line = name.span().start().line;
    let messages = missing.into_iter().map(|text| format!("`{name}` {text}"));
    messages.map(|message| Problem { line, message }).collect()
}

/// Lines of the documentation of an item, without the space in front of them.
///
/// # Arguments
///
/// * `attributes` - Attributes of the item. `///` is one of them.
fn documentation(attributes: &[Attribute]) -> Vec<String> {
    let mut lines = Vec::new();
    for attribute in attributes {
        if let Meta::NameValue(pair) = &attribute.meta
            && pair.path.is_ident("doc")
            && let Expr::Lit(ExprLit {
                lit: Lit::Str(text),
                ..
            }) = &pair.value
        {
            lines.extend(text.value().lines().map(|line| line.trim().to_string()));
        }
    }
    lines
}

/// Lines from a title to the next one. Empty if the title is missing.
///
/// # Arguments
///
/// * `documentation` - Lines to search in.
/// * `title` - The whole line of the title, such as `# Errors`.
pub fn section<'a>(documentation: &'a [String], title: &str) -> &'a [String] {
    let Some(start) = documentation.iter().position(|line| line == title) else {
        return &[];
    };
    let rest = &documentation[start + 1..];
    &rest[..next_title(rest)]
}

/// Index of the first title, or the number of lines without any. In an example, `# ` hides a
/// line instead.
///
/// # Arguments
///
/// * `lines` - Lines to search in.
fn next_title(lines: &[String]) -> usize {
    let mut is_example = false;
    let title = lines.iter().position(|line| {
        is_example ^= line.starts_with("```");
        !is_example && line.starts_with("# ")
    });
    title.unwrap_or(lines.len())
}

/// Whether something is written before the first section.
///
/// # Arguments
///
/// * `documentation` - Lines of the documentation.
pub fn has_summary(documentation: &[String]) -> bool {
    let summary = &documentation[..next_title(documentation)];
    summary.iter().any(|line| !line.is_empty())
}

/// Tells how the section of the arguments differs from the declaration.
///
/// # Arguments
///
/// * `declared` - Names in the declaration.
/// * `documented` - Names in the section.
pub fn difference(declared: &[String], documented: &[String]) -> String {
    let absent = without(declared, documented);
    let unknown = without(documented, declared);
    match (absent.is_empty(), unknown.is_empty()) {
        (false, _) => format!("does not describe {absent} in `# Arguments`"),
        (true, false) => format!("describes {unknown}, which it does not take"),
        (true, true) => "describes its arguments in another order".to_string(),
    }
}

/// Writes the names of a list that are not in another one.
///
/// # Arguments
///
/// * `names` - The names to write.
/// * `others` - The names to leave out.
fn without(names: &[String], others: &[String]) -> String {
    let names = names.iter().filter(|name| !others.contains(name));
    let names: Vec<_> = names.map(|name| format!("`{name}`")).collect();
    names.join(", ")
}

/// Whether a function returns a `Result`, or an alias such as `LoadResult<T>`.
///
/// # Arguments
///
/// * `function` - The function to look at.
fn can_fail(function: &Function<'_>) -> bool {
    let ReturnType::Type(_, output) = &function.signature.output else {
        return false;
    };
    let Type::Path(output) = output.as_ref() else {
        return false;
    };
    output.path.segments.last().is_some_and(|segment| {
        let is_alias = segment.ident.to_string().ends_with("Result");
        segment.ident == "Result" || (is_alias && !segment.arguments.is_empty())
    })
}
