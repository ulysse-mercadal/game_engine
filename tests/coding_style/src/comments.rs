use crate::Problem;
use proc_macro2::{TokenStream, TokenTree};
use std::ops::Range;

/// Start of the only comment allowed in the code, which Clippy asks for.
const SAFETY: &str = "// SAFETY:";

pub const MESSAGE: &str =
    "comment in the code: name things better, or move it to the documentation";

/// Finds the comments that are not documentation.
///
/// # Arguments
///
/// * `source` - Content of the file.
/// * `tokens` - The same content, cut into tokens.
pub fn check(source: &str, tokens: TokenStream) -> Vec<Problem> {
    let mut places = Vec::new();
    collect(tokens, &mut places);
    let starts = places.iter().map(|place| place.start);
    let ends = places.iter().map(|place| place.end);
    let gaps = std::iter::once(0)
        .chain(ends)
        .zip(starts.chain([source.len()]));
    gaps.filter(|(start, end)| start < end)
        .flat_map(|(start, end)| check_gap(source, start..end))
        .collect()
}

/// Lists where the tokens are, in the order of the file. Comments are not tokens, so
/// they are in the gaps.
///
/// # Arguments
///
/// * `tokens` - What to list, groups included.
/// * `places` - Receives the range of bytes of each token.
fn collect(tokens: TokenStream, places: &mut Vec<Range<usize>>) {
    for token in tokens {
        match token {
            TokenTree::Group(group) => {
                places.push(group.span_open().byte_range());
                collect(group.stream(), places);
                places.push(group.span_close().byte_range());
            }
            token => places.push(token.span().byte_range()),
        }
    }
}

/// Finds the comments between two tokens, except those that explain unsafe code.
///
/// # Arguments
///
/// * `source` - Content of the file.
/// * `gap` - Bytes between the two tokens.
fn check_gap(source: &str, gap: Range<usize>) -> Vec<Problem> {
    let mut problems = Vec::new();
    let is_unsafe = is_unsafe(&source[gap.end..]);
    let mut place = gap.start;
    while let Some(start) = next_comment(&source[place..gap.end]) {
        let comment = &source[place + start..gap.end];
        if !(is_unsafe && comment.starts_with(SAFETY)) {
            problems.push(Problem {
                line: line_of(source, place + start),
                message: MESSAGE.to_string(),
            });
        }
        place += start + length(comment);
    }
    problems
}

/// Whether the statement or the item that comes next uses `unsafe`.
///
/// # Arguments
///
/// * `code` - Starts with it, and goes on until the end of the file.
fn is_unsafe(code: &str) -> bool {
    let next = code.split(';').next();
    next.is_some_and(|code| code.contains("unsafe"))
}

/// Index of the first comment of a text.
///
/// # Arguments
///
/// * `text` - Spaces and comments, without any code.
fn next_comment(text: &str) -> Option<usize> {
    text.find("//").into_iter().chain(text.find("/*")).min()
}

/// Number of bytes of a comment. Lines that follow each other are a single comment.
///
/// # Arguments
///
/// * `text` - Starts with the comment, and may go on with spaces and other comments.
fn length(text: &str) -> usize {
    if text.starts_with("/*") {
        return text.find("*/").map_or(text.len(), |end| end + "*/".len());
    }
    let lines = text.split_inclusive('\n');
    lines
        .take_while(|line| line.trim_start().starts_with("//"))
        .map(str::len)
        .sum()
}

/// Line of a byte, from 1.
///
/// # Arguments
///
/// * `source` - Content of the file.
/// * `offset` - Index of the byte.
fn line_of(source: &str, offset: usize) -> usize {
    source[..offset].matches('\n').count() + 1
}
