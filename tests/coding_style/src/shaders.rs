use crate::arguments;
use crate::nesting::DEEPEST;
use crate::sections::{difference, has_summary, section};
use crate::{Problem, comments, nesting};
use std::ops::Range;

/// What the pipeline calls. No function of the shader gives the arguments, so they are not
/// described.
const STAGES: [&str; 3] = ["@vertex", "@fragment", "@compute"];

/// A function of a shader.
struct Function<'a> {
    name: &'a str,
    /// Names, in the order of the declaration.
    arguments: Vec<String>,
    /// The lines of the file from its declaration to its end, from 0.
    lines: Range<usize>,
}

/// Finds what breaks the rules in a shader, from top to bottom.
///
/// # Arguments
///
/// * `source` - Content of a WGSL file.
pub fn check(source: &str) -> Vec<Problem> {
    let lines: Vec<_> = source.lines().collect();
    let functions = functions(&lines);
    let mut problems = comments(&lines, &functions);
    for function in &functions {
        problems.extend(check_documentation(&lines, function));
        problems.extend(check_nesting(&lines, function));
    }
    problems.sort();
    problems
}

/// The functions of a shader. Each one starts and ends at the left of a line.
///
/// # Arguments
///
/// * `lines` - Lines of the file.
fn functions<'a>(lines: &[&'a str]) -> Vec<Function<'a>> {
    let mut functions = Vec::new();
    for (start, line) in lines.iter().enumerate() {
        let Some((name, _)) = declaration(line).and_then(|it| it.split_once('(')) else {
            continue;
        };
        let rest = &lines[start..];
        let end = rest.iter().position(|line| ends_function(line));
        let end = end.map_or(lines.len(), |end| start + end + 1);
        functions.push(Function {
            name,
            arguments: declared(&lines[start..end].join("\n")),
            lines: start..end,
        });
    }
    functions
}

/// What follows `fn` on a line that declares a function, which can start with attributes.
///
/// # Arguments
///
/// * `line` - A line of the file.
fn declaration(line: &str) -> Option<&str> {
    match line.split_once(" fn ") {
        Some((attributes, declaration)) if attributes.starts_with('@') => Some(declaration),
        _ => line.strip_prefix("fn "),
    }
}

/// Whether a line is the last one of a function. A short function can be on a single line.
///
/// # Arguments
///
/// * `line` - A line of the function.
fn ends_function(line: &str) -> bool {
    let is_declaration = declaration(line).is_some() || line.starts_with(')');
    line.starts_with('}') || (is_declaration && line.trim_end().ends_with('}'))
}

/// The names of the arguments of a function, in order.
///
/// # Arguments
///
/// * `code` - Starts with the declaration of the function.
fn declared(code: &str) -> Vec<String> {
    let mut depth = 0;
    let mut names = vec![String::new()];
    let code = code.find('(').map_or("", |start| &code[start..]);
    for letter in code.chars() {
        match letter {
            '(' | '<' => depth += 1,
            ')' | '>' => depth -= 1,
            ',' if depth == 1 => names.push(String::new()),
            _ => names
                .iter_mut()
                .last()
                .into_iter()
                .for_each(|it| it.push(letter)),
        }
        if depth == 0 {
            break;
        }
    }
    let names = names.iter().filter_map(|name| name.split_once(':'));
    names.map(|(name, _)| name.trim().to_owned()).collect()
}

/// Finds the comments that are not documentation. Nothing is documented inside a function.
///
/// # Arguments
///
/// * `lines` - Lines of the file.
/// * `functions` - Its functions.
fn comments(lines: &[&str], functions: &[Function]) -> Vec<Problem> {
    let is_inside = |line: usize| functions.iter().any(|it| it.lines.contains(&line));
    let is_wrong = |index: usize, line: &str| {
        let is_documentation = line.trim_start().starts_with("///") && !is_inside(index);
        !is_documentation && (line.contains("//") || line.contains("/*"))
    };
    let wrong = lines.iter().enumerate();
    let wrong = wrong.filter(|(index, line)| is_wrong(*index, line));
    wrong
        .map(|(index, _)| Problem {
            line: index + 1,
            message: comments::MESSAGE.to_owned(),
        })
        .collect()
}

/// Checks that a function says what it does and what it takes.
///
/// # Arguments
///
/// * `lines` - Lines of the file.
/// * `function` - The function.
fn check_documentation(lines: &[&str], function: &Function) -> Vec<Problem> {
    let above = lines[..function.lines.start].iter().rev();
    let above = above.take_while(|line| line.starts_with('@') || line.starts_with("///"));
    let mut above: Vec<_> = above.collect();
    above.reverse();
    let own = &lines[function.lines.start];
    let mut attributes = above.iter().chain([&own]).filter(|it| it.starts_with('@'));
    let is_stage = attributes.any(|line| STAGES.iter().any(|stage| line.contains(stage)));
    let documentation = above.iter().filter_map(|line| line.strip_prefix("///"));
    let documentation: Vec<_> = documentation.map(|line| line.trim().to_owned()).collect();
    let documented = arguments::documented(section(&documentation, "# Arguments"));
    let mut missing = Vec::new();
    if !has_summary(&documentation) {
        missing.push("says nothing about what it does".to_owned());
    }
    if !is_stage && documented != function.arguments {
        missing.push(difference(&function.arguments, &documented));
    }
    let messages = missing
        .iter()
        .map(|text| format!("`{}` {text}", function.name));
    let line = function.lines.start + 1;
    messages.map(|message| Problem { line, message }).collect()
}

/// Checks that conditions and loops are not too deep inside each other.
///
/// # Arguments
///
/// * `lines` - Lines of the file.
/// * `function` - The function.
fn check_nesting(lines: &[&str], function: &Function) -> Option<Problem> {
    let mut blocks = Vec::new();
    let mut before = String::new();
    for (index, line) in lines[function.lines.clone()].iter().enumerate() {
        for letter in line.chars() {
            match letter {
                '{' => blocks.push(is_level(&std::mem::take(&mut before))),
                '}' => {
                    blocks.pop();
                    before.clear();
                }
                ';' if !is_open(&before) => before.clear(),
                _ => before.push(letter),
            }
            if blocks.iter().filter(|is_level| **is_level).count() > DEEPEST {
                return Some(Problem {
                    line: function.lines.start + index + 1,
                    message: nesting::message(function.name),
                });
            }
        }
    }
    None
}

/// Whether some code ends inside parentheses, such as those of a `for`.
///
/// # Arguments
///
/// * `code` - The code.
fn is_open(code: &str) -> bool {
    code.matches('(').count() > code.matches(')').count()
}

/// Whether a block is the one of a condition or of a loop.
///
/// # Arguments
///
/// * `before` - The code between the last statement and the block.
fn is_level(before: &str) -> bool {
    let word = before.trim().split([' ', '(']).next();
    word.is_some_and(|word| ["if", "else", "for", "while", "loop", "switch"].contains(&word))
}
