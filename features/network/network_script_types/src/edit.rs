//! Changes the text of a script where a block is.

use crate::{Block, Body, Path, Script, parse};
use network_types::NetworkError;
use std::ops::Range;

/// A change that the user makes with blocks.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Another text for a part.
    Replace(Range<usize>, String),
    /// The same for several parts, which do not touch.
    Several(Vec<(Range<usize>, String)>),
    /// The same for a value, which stays a single one.
    Value(Range<usize>, String),
    /// A new block before the one that is there, or after the last one.
    Insert(Path, String),
    Remove(Path),
    /// From a place to another. Both are places before the change.
    Move(Path, Path),
}

impl Script {
    /// The script with a change. Fails if it would not be Lua anymore.
    pub fn edit(&self, edit: &Edit) -> Result<Self, NetworkError> {
        let missing = || NetworkError::new("the block is gone");
        let mut text = self.text.clone();
        match edit {
            Edit::Replace(span, new) => {
                self.text.get(span.clone()).ok_or_else(missing)?;
                text.replace_range(span.clone(), new);
            }
            Edit::Several(parts) => {
                let mut parts = parts.clone();
                // The last ones first, not to move the others.
                parts.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
                for (span, new) in parts {
                    text.get(span.clone()).ok_or_else(missing)?;
                    text.replace_range(span, &new);
                }
            }
            Edit::Value(span, new) => {
                if !parse::is_value(new) {
                    return Err(NetworkError::new(format!("`{new}` is not a value")));
                }
                self.text.get(span.clone()).ok_or_else(missing)?;
                text.replace_range(span.clone(), new);
            }
            Edit::Insert(place, new) => {
                let (at, lines) = self.insertion(place, new).ok_or_else(missing)?;
                text.insert_str(at, &lines);
            }
            Edit::Remove(block) => {
                let block = self.block(block).ok_or_else(missing)?;
                text.replace_range(self.lines_of(block), "");
            }
            Edit::Move(from, to) if to.is_in(from) || *to == from.after(1) => {}
            Edit::Move(from, to) => {
                let block = self.block(from).ok_or_else(missing)?;
                let moved = unindent(&self.text, block.whole());
                let (at, lines) = self.insertion(to, &moved).ok_or_else(missing)?;
                let gone = self.lines_of(block);
                // Never inside of what goes away. The last one first, not to move the other.
                if at <= gone.start {
                    text.replace_range(gone, "");
                    text.insert_str(at, &lines);
                } else {
                    text.insert_str(at, &lines);
                    text.replace_range(gone, "");
                }
            }
        }
        Self::parse(text)
    }

    /// Where a new block goes in the text, and what to write there.
    fn insertion(&self, place: &Path, new: &str) -> Option<(usize, String)> {
        let body = self.body_at(place)?;
        let new = indent(new, body.indent);
        let before = match place.index.checked_sub(1) {
            Some(before) => Some(body.blocks.get(before)?),
            None => None,
        };
        if before.is_none() && body.start == 0 {
            return Some(self.before_all(body, &new));
        }
        let at = before.map_or(body.start, |block| block.span.end);
        let end = self.text[at..]
            .find('\n')
            .map_or(self.text.len(), |it| at + it);
        let rest = self.text[at..end].trim_start_matches([' ', ';']);
        if rest.is_empty() || rest.starts_with("--") && !rest.starts_with("--[") {
            return Some((end, format!("\n{new}")));
        }
        // Something follows on the same line.
        let around = body.indent.saturating_sub(4);
        let margin = match place.index < body.blocks.len() {
            true => body.indent,
            false => around,
        };
        Some((at, format!("\n{new}\n{}", " ".repeat(margin))))
    }

    /// At the start of the script.
    fn before_all(&self, body: &Body, new: &str) -> (usize, String) {
        match body.blocks.first() {
            Some(first) => {
                // A comment at the top is about the whole script.
                let comment = first.comment.as_ref().filter(|it| it.start > 0);
                let start = comment.map_or(first.span.start, |it| it.start);
                (start, format!("{new}\n"))
            }
            None => {
                let has_line = self.text.is_empty() || self.text.ends_with('\n');
                let line = if has_line { "" } else { "\n" };
                (self.text.len(), format!("{line}{new}\n"))
            }
        }
    }

    /// What goes away with a block: its lines, if it is alone there.
    fn lines_of(&self, block: &Block) -> Range<usize> {
        let whole = block.whole();
        let start = self.text[..whole.start].rfind('\n').map_or(0, |it| it + 1);
        let end = self.text[whole.end..].find('\n');
        let end = end.map_or(self.text.len(), |it| whole.end + it + 1);
        let is_alone = self.text[start..whole.start].trim().is_empty()
            && self.text[whole.end..end]
                .trim_matches([' ', '\n', '\r', ';'])
                .is_empty();
        if is_alone { start..end } else { whole }
    }
}

/// A text with several lines inside cannot move without changing.
fn has_long_text(text: &str) -> bool {
    text.contains("[[") || text.contains("[=")
}

fn indent(text: &str, margin: usize) -> String {
    let margin = " ".repeat(margin);
    if has_long_text(text) {
        return margin + text;
    }
    let lines = text.lines().map(|line| match line.is_empty() {
        true => String::new(),
        false => format!("{margin}{line}"),
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// The text of a part, as if it was at the start of its lines.
fn unindent(text: &str, part: Range<usize>) -> String {
    let start = text[..part.start].rfind('\n').map_or(0, |it| it + 1);
    let before = &text[start..part.start];
    let part = &text[part];
    if has_long_text(part) || !before.trim().is_empty() {
        return part.to_owned();
    }
    let lines = part.lines().enumerate().map(|(index, line)| match index {
        0 => line,
        _ => line.strip_prefix(before).unwrap_or(line.trim_start()),
    });
    lines.collect::<Vec<_>>().join("\n")
}
