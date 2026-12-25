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
    /// Prepares a change.
    ///
    /// # Arguments
    ///
    /// * `span` - What goes away. It can be empty.
    /// * `text` - What to write there.
    /// * `kind` - What the text is.
    pub fn new(span: Range<usize>, text: impl Into<String>, kind: PartKind) -> Self {
        let text = text.into();
        Self { span, text, kind }
    }

    /// Whether two changes are about the same letters.
    ///
    /// # Arguments
    ///
    /// * `other` - The other change.
    pub fn touches(&self, other: &Self) -> bool {
        self.span.start < other.span.end && other.span.start < self.span.end
    }
}

/// Writes parts in a text. Also gives where the values are then. What is added at a
/// place comes before what is replaced there. A space is added beside a sign or a value
/// that would otherwise join what is next to it.
///
/// # Arguments
///
/// * `text` - The text.
/// * `parts` - What to write. They do not touch each other.
///
/// # Panics
///
/// Panics if two parts touch each other, or if one is not in the text.
pub fn write_parts(text: &str, mut parts: Vec<Part>) -> (String, Vec<Range<usize>>) {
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

/// Whether two texts would mean something else without a space between them. This is
/// also so for signs, such as `--`, `[[`, `//` or `<=`.
///
/// # Arguments
///
/// * `left` - The first text.
/// * `right` - The one that follows.
fn are_joined(left: &str, right: &str) -> bool {
    let (Some(left), Some(right)) = (left.chars().last(), right.chars().next()) else {
        return false;
    };
    let is_word = |it: char| it.is_alphanumeric() || it == '_' || it == '.';
    let are_signs =
        left == right && "-[/<>=".contains(left) || right == '=' && "<>~".contains(left);
    is_word(left) && is_word(right) || are_signs
}
