//! Changes the text of a script where a block is.

use crate::operand::{is_operand, operation, structure};
use crate::part::{Part, PartKind, write_parts};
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

fn missing() -> NetworkError {
    NetworkError::new("the block is gone")
}

impl Script {
    /// The script with a change.
    ///
    /// # Arguments
    ///
    /// * `edit` - The change.
    ///
    /// # Errors
    ///
    /// Fails if the change is about something that is not there, if a new value is not
    /// exactly one value, or if the result would not be Lua anymore.
    pub fn edit(&self, edit: &Edit) -> Result<Self, NetworkError> {
        self.edit_all(std::slice::from_ref(edit))
    }

    /// The script with changes that were made at the same time. If two of them are
    /// about the same part, the first one wins. Those that add, move or remove blocks
    /// come last, because the others need the places of the text before them. They are
    /// made one after the other, so each place is the one after the changes of blocks
    /// before it.
    ///
    /// # Arguments
    ///
    /// * `edits` - The changes.
    ///
    /// # Errors
    ///
    /// Fails if a change is about something that is not there, if a new value is not
    /// exactly one value, or if the result would not be Lua anymore. Also fails if the
    /// changes together would make an operation take other values than before, even if
    /// each one is right alone. This last check is left out as soon as one change is a
    /// `Replace` or a `Several`.
    pub fn edit_all(&self, edits: &[Edit]) -> Result<Self, NetworkError> {
        let mut parts = Vec::<Part>::new();
        for edit in edits.iter().filter(|edit| !edit.is_about_blocks()) {
            for part in self.parts_of(edit)? {
                self.text.get(part.span.clone()).ok_or_else(missing)?;
                if !parts.iter().any(|other| other.touches(&part)) {
                    parts.push(part);
                }
            }
        }
        let is_free = parts.iter().any(|part| part.kind == PartKind::Text);
        let mut script = match is_free {
            true => self.replace(parts)?.0,
            false => self.replace_values(parts)?,
        };
        for edit in edits.iter().filter(|edit| edit.is_about_blocks()) {
            script = Self::parse(script.with_blocks(edit).ok_or_else(missing)?)?;
        }
        Ok(script)
    }

    /// The script with some parts changed, and where the new values are in it.
    ///
    /// # Arguments
    ///
    /// * `parts` - What changes, and where.
    fn replace(&self, mut parts: Vec<Part>) -> Result<(Self, Vec<Range<usize>>), NetworkError> {
        for part in &mut parts {
            part.text = self.with_line_ends(&part.text);
        }
        let (text, values) = write_parts(&self.text, parts);
        Ok((Self::parse(text)?, values))
    }

    /// The script with some parts changed. Fails if an operation would take other
    /// values than before.
    ///
    /// # Arguments
    ///
    /// * `parts` - What changes, and where.
    fn replace_values(&self, parts: Vec<Part>) -> Result<Self, NetworkError> {
        let values = parts.iter().filter(|part| part.kind == PartKind::Value);
        let old: Vec<_> = values.map(|part| part.span.clone()).collect();
        let (changed, new) = self.replace(parts)?;
        match structure(self, &old) == structure(&changed, &new) {
            true => Ok(changed),
            false => Err(NetworkError::new("operations would take other values")),
        }
    }

    /// What a change that is not about blocks writes.
    ///
    /// # Arguments
    ///
    /// * `edit` - The change.
    fn parts_of(&self, edit: &Edit) -> Result<Vec<Part>, NetworkError> {
        let free = |span: &Range<usize>, new: &str| Part::new(span.clone(), new, PartKind::Text);
        Ok(match edit {
            Edit::Replace(span, new) => vec![free(span, new)],
            Edit::Several(parts) => parts.iter().map(|(span, new)| free(span, new)).collect(),
            Edit::Value(span, new) => vec![self.value_part(span, new)?],
            Edit::Operator(span, new) => self.operator_parts(span, new)?,
            Edit::Insert(..) | Edit::Remove(_) | Edit::Move(..) => Vec::new(),
        })
    }

    /// Prepares the change of a value. Adds parentheses if the new one is an operation
    /// inside of another operation, or if it would not be right without them.
    ///
    /// # Arguments
    ///
    /// * `span` - Where the value is.
    /// * `new` - The new value.
    fn value_part(&self, span: &Range<usize>, new: &str) -> Result<Part, NetworkError> {
        if !parse::is_value(new) {
            return Err(NetworkError::new(format!("`{new}` is not a value")));
        }
        self.text.get(span.clone()).ok_or_else(missing)?;
        let part = Part::new(span.clone(), new, PartKind::Value);
        let is_simple = !(is_operand(self, span) && parse::is_operation(new));
        if is_simple && self.replace_values(vec![part.clone()]).is_ok() {
            return Ok(part);
        }
        Ok(Part {
            text: format!("({new})"),
            ..part
        })
    }

    /// Prepares the change of the sign of an operation. Adds parentheses if the new one
    /// would take other values.
    ///
    /// # Arguments
    ///
    /// * `span` - Where the sign is.
    /// * `new` - The new sign.
    fn operator_parts(&self, span: &Range<usize>, new: &str) -> Result<Vec<Part>, NetworkError> {
        let operation = operation(self, span).ok_or_else(missing)?;
        let mut parts = vec![Part::new(span.clone(), new, PartKind::Sign)];
        if self.replace_values(parts.clone()).is_ok() {
            return Ok(parts);
        }
        let mut group = |span: Range<usize>| {
            parts.push(Part::new(span.start..span.start, "(", PartKind::Sign));
            parts.push(Part::new(span.end..span.end, ")", PartKind::Sign));
        };
        operation.operands.into_iter().for_each(&mut group);
        if operation.is_operand {
            group(operation.span);
        }
        Ok(parts)
    }

    /// The text with a change of its blocks. `None` if a place does not exist. A block
    /// that would go inside of itself stays where it is. When a block moves, the change
    /// that is the farthest in the text is made first, not to move the other.
    ///
    /// # Arguments
    ///
    /// * `edit` - The change.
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
    /// It stays as it is if it has a text of several lines inside, or if something is
    /// before it on its line.
    ///
    /// # Arguments
    ///
    /// * `block` - The block.
    ///
    /// # Panics
    ///
    /// Panics if the block is not in the text of this script, such as one of another
    /// script.
    pub fn copy_of(&self, block: &Block) -> String {
        unindent(&self.text, block.whole())
    }

    /// A text whose lines end as those of the script, because some files end them as
    /// Windows does.
    ///
    /// # Arguments
    ///
    /// * `text` - The text.
    fn with_line_ends(&self, text: &str) -> String {
        let text = text.replace("\r\n", "\n");
        match self.text.contains("\r\n") {
            true => text.replace('\n', "\r\n"),
            false => text,
        }
    }

    /// Where a new block goes in the text, and what to write there. `None` if the place
    /// does not exist.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the new block goes.
    /// * `new` - Text of the new block.
    fn insertion(&self, place: &Path, new: &str) -> Option<(usize, String)> {
        let (at, lines) = self.insertion_lines(place, new)?;
        Some((at, self.with_line_ends(&lines)))
    }

    /// Same as [`Self::insertion`], before the ends of the lines are those of the
    /// script. If something follows on the same line, it goes to a line of its own.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the new block goes.
    /// * `new` - Text of the new block.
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
        let is_last = place.index >= body.blocks.len();
        let margin = match is_last {
            true => body.around(),
            false => &body.indent,
        };
        Some((at, format!("\n{new}\n{margin}")))
    }

    /// Where a block goes at the start of the script, and what to write there. It goes
    /// before the first block and its comments, or at the end of a script without
    /// blocks.
    ///
    /// # Arguments
    ///
    /// * `body` - The body of the script.
    /// * `new` - Text of the new block.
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

    /// What goes away with a block: its lines, if it is alone there, or else its text
    /// and the `;` that ends it.
    ///
    /// # Arguments
    ///
    /// * `block` - The block.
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

/// Whether a text has another one inside that takes several lines. It cannot move
/// without changing.
///
/// # Arguments
///
/// * `text` - The text.
fn has_long_text(text: &str) -> bool {
    let ends = ["[[", "[=", "\\\n", "\\\r"];
    ends.iter().any(|end| text.contains(end))
}

/// Moves lines to the right. A text that would change stays as it is, except its first
/// line.
///
/// # Arguments
///
/// * `text` - The text.
/// * `margin` - What to write before each line.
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
///
/// # Arguments
///
/// * `text` - The text.
/// * `part` - Where it is.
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
