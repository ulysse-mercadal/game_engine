//! Texts that take the place of parts of a script.

use std::ops::Range;

#[derive(Clone, Debug)]
pub struct Part {
    pub span: Range<usize>,
    pub text: String,
    pub kind: PartKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    /// Anything, written as it is.
    Text,
    /// A sign or a parenthesis.
    Sign,
    /// One value.
    Value,
}

impl Part {
    pub fn new(span: Range<usize>, text: impl Into<String>, kind: PartKind) -> Self {
        let text = text.into();
        Self { span, text, kind }
    }

    pub fn touches(&self, other: &Self) -> bool {
        self.span.start < other.span.end && other.span.start < self.span.end
    }
}

/// Writes parts in a text. Also gives where the values are then.
pub fn write_parts(text: &str, mut parts: Vec<Part>) -> (String, Vec<Range<usize>>) {
    // What is added at a place comes before what is replaced there.
    parts.sort_by_key(|part| (part.span.start, part.span.end));
    let mut written = String::new();
    let mut values = Vec::new();
    let mut end = 0;
    for part in parts {
        written += &text[end..part.span.start];
        end = part.span.end;
        let is_code = part.kind != PartKind::Text;
        if is_code && are_joined(&written, &part.text) {
            written.push(' ');
        }
        let start = written.len();
        written += &part.text;
        if part.kind == PartKind::Value {
            values.push(start..written.len());
        }
        if is_code && are_joined(&part.text, &text[end..]) {
            written.push(' ');
        }
    }
    written += &text[end..];
    (written, values)
}

/// Whether two texts would mean something else without a space between them.
fn are_joined(left: &str, right: &str) -> bool {
    let (Some(left), Some(right)) = (left.chars().last(), right.chars().next()) else {
        return false;
    };
    let is_word = |it: char| it.is_alphanumeric() || it == '_' || it == '.';
    // Such as `--`, `[[`, `//` or `<=`.
    let are_signs =
        left == right && "-[/<>=".contains(left) || right == '=' && "<>~".contains(left);
    is_word(left) && is_word(right) || are_signs
}
