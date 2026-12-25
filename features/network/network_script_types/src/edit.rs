//! Changes the text of a script where a block is.

use crate::operand::{is_operand, structure};
use crate::{Block, Body, Path, Script, parse};
use network_types::NetworkError;
use std::ops::Range;

/// A change that the user makes with blocks.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Another text for a part.
    Replace(Range<usize>, String),
    /// The same for several parts.
    Several(Vec<(Range<usize>, String)>),
    /// The same for a value, which stays a single one.
    Value(Range<usize>, String),
    /// Another sign for an operation, on the same values.
    Operator(Range<usize>, String),
    /// A new block before the one that is there, or after the last one.
    Insert(Path, String),
    Remove(Path),
    /// From a place to another. Both are places before the change.
    Move(Path, Path),
}

impl Edit {
    /// Whether it adds, moves or removes blocks.
    fn is_about_blocks(&self) -> bool {
        matches!(self, Self::Insert(..) | Self::Remove(_) | Self::Move(..))
    }
}

/// Texts that replace parts.
type Parts = Vec<(Range<usize>, String)>;

fn missing() -> NetworkError {
    NetworkError::new("the block is gone")
}

impl Script {
    /// The script with a change. Fails if it would not be Lua anymore.
    pub fn edit(&self, edit: &Edit) -> Result<Self, NetworkError> {
        self.edit_all(std::slice::from_ref(edit))
    }

    /// The script with changes that were made at the same time. If two of them are about the
    /// same part, the first one wins.
    pub fn edit_all(&self, edits: &[Edit]) -> Result<Self, NetworkError> {
        let mut parts = Parts::new();
        for edit in edits.iter().filter(|edit| !edit.is_about_blocks()) {
            for (span, text) in self.parts_of(edit)? {
                self.text.get(span.clone()).ok_or_else(missing)?;
                let touches =
                    |other: &Range<usize>| span.start < other.end && other.start < span.end;
                if !parts.iter().any(|(other, _)| touches(other)) {
                    parts.push((span, text));
                }
            }
        }
        let mut script = self.replace(parts)?;
        // The places of blocks are still the same.
        for edit in edits.iter().filter(|edit| edit.is_about_blocks()) {
            script = Self::parse(script.with_blocks(edit).ok_or_else(missing)?)?;
        }
        Ok(script)
    }

    fn replace(&self, mut parts: Parts) -> Result<Self, NetworkError> {
        // The last ones first, not to move the others.
        parts.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
        let mut text = self.text.clone();
        for (span, new) in parts {
            text.replace_range(span, &self.with_line_ends(&new));
        }
        Self::parse(text)
    }

    /// What a change that is not about blocks writes.
    fn parts_of(&self, edit: &Edit) -> Result<Parts, NetworkError> {
        Ok(match edit {
            Edit::Replace(span, new) => vec![(span.clone(), new.clone())],
            Edit::Several(parts) => parts.clone(),
            Edit::Value(span, new) => {
                if !parse::is_value(new) {
                    return Err(NetworkError::new(format!("`{new}` is not a value")));
                }
                // Another operation around would take a part of this one.
                let needs_group = is_operand(self, span) && parse::is_operation(new);
                let new = match needs_group {
                    true => format!("({new})"),
                    false => new.clone(),
                };
                vec![(span.clone(), new)]
            }
            Edit::Operator(span, new) => self.operator_parts(span, new)?,
            Edit::Insert(..) | Edit::Remove(_) | Edit::Move(..) => Vec::new(),
        })
    }

    /// Adds parentheses if the new sign would take other values.
    fn operator_parts(&self, span: &Range<usize>, new: &str) -> Result<Parts, NetworkError> {
        let simple = vec![(span.clone(), new.to_owned())];
        let changed = self.replace(simple.clone())?;
        if structure(&changed) == structure(self) {
            return Ok(simple);
        }
        let operation = crate::operand::operation(self, span).ok_or_else(missing)?;
        let mut parts = simple;
        let mut group = |span: Range<usize>| {
            parts.push((span.start..span.start, "(".to_owned()));
            parts.push((span.end..span.end, ")".to_owned()));
        };
        operation.operands.into_iter().for_each(&mut group);
        if operation.is_operand {
            group(operation.span);
        }
        Ok(parts)
    }

    /// The text with a change of its blocks.
    fn with_blocks(&self, edit: &Edit) -> Option<String> {
        let mut text = self.text.clone();
        match edit {
            Edit::Insert(place, new) => {
                let (at, lines) = self.insertion(place, new)?;
                text.insert_str(at, &lines);
            }
            Edit::Remove(block) => text.replace_range(self.lines_of(self.block(block)?), ""),
            Edit::Move(from, to) if !to.is_in(from) && *to != from.after(1) => {
                let block = self.block(from)?;
                let (at, lines) = self.insertion(to, &self.copy_of(block))?;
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
            _ => {}
        }
        Some(text)
    }

    /// The text of a block with its comments, as if it was at the start of its lines.
    pub fn copy_of(&self, block: &Block) -> String {
        unindent(&self.text, block.whole())
    }

    /// Some files end their lines as Windows does.
    fn with_line_ends(&self, text: &str) -> String {
        let text = text.replace("\r\n", "\n");
        match self.text.contains("\r\n") {
            true => text.replace('\n', "\r\n"),
            false => text,
        }
    }

    /// Where a new block goes in the text, and what to write there.
    fn insertion(&self, place: &Path, new: &str) -> Option<(usize, String)> {
        let (at, lines) = self.insertion_lines(place, new)?;
        Some((at, self.with_line_ends(&lines)))
    }

    fn insertion_lines(&self, place: &Path, new: &str) -> Option<(usize, String)> {
        let body = self.body_at(place)?;
        let new = indent(new, &body.indent);
        let before = match place.index.checked_sub(1) {
            Some(before) => Some(body.blocks.get(before)?),
            None => None,
        };
        if before.is_none() && body.start == 0 {
            return Some(self.before_all(body, &new));
        }
        let at = before.map_or(body.start, |block| block.span.end);
        let line = self.text[at..].lines().next().unwrap_or_default();
        let end = at + line.len();
        let rest = self.text[at..end].trim_start_matches([' ', ';']);
        if rest.is_empty() || rest.starts_with("--") && !rest.starts_with("--[") {
            return Some((end, format!("\n{new}")));
        }
        // Something follows on the same line.
        let is_last = place.index >= body.blocks.len();
        let margin = match is_last {
            true => body.around(),
            false => &body.indent,
        };
        Some((at, format!("\n{new}\n{margin}")))
    }

    /// At the start of the script.
    fn before_all(&self, body: &Body, new: &str) -> (usize, String) {
        match body.blocks.first() {
            Some(first) => (first.whole().start, format!("{new}\n")),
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
        if is_alone {
            return start..end;
        }
        // The end of a statement goes with it.
        let rest = &self.text[whole.end..];
        let kept = rest.trim_start_matches([' ', '\t']);
        match kept.strip_prefix(';') {
            Some(kept) => {
                let kept = kept.trim_start_matches([' ', '\t']);
                whole.start..self.text.len() - kept.len()
            }
            None => whole,
        }
    }
}

/// A text with several lines inside cannot move without changing.
fn has_long_text(text: &str) -> bool {
    let ends = ["[[", "[=", "\\\n", "\\\r"];
    ends.iter().any(|end| text.contains(end))
}

fn indent(text: &str, margin: &str) -> String {
    if has_long_text(text) {
        return format!("{margin}{text}");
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
