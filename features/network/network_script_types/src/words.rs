//! What the text of a script is made of, for its colors. It works for a text that is not
//! complete.

use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub span: Range<usize>,
    pub kind: WordKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordKind {
    Comment,
    Text,
    Number,
    /// A word of Lua, such as `if`.
    Keyword,
    Name,
    /// Spaces and signs.
    Other,
}

const KEYWORDS: [&str; 22] = [
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in",
    "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];

/// Whether a text can be the name of something in Lua.
///
/// # Arguments
///
/// * `text` - The text.
pub fn is_name(text: &str) -> bool {
    let mut letters = text.chars();
    let first = letters.next();
    first.is_some_and(|it| it.is_ascii_alphabetic() || it == '_')
        && letters.all(|it| it.is_ascii_alphanumeric() || it == '_')
        && !KEYWORDS.contains(&text)
}

/// The words of a text, with the spaces between them. They cover the whole text, in
/// order.
///
/// # Arguments
///
/// * `text` - The text.
pub fn words(text: &str) -> Vec<Word> {
    let mut words = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let (kind, size) = first(&text[start..]);
        let end = start + size;
        words.push(Word {
            span: start..end,
            kind,
        });
        start = end;
    }
    words
}

/// What a text starts with, and its size.
///
/// # Arguments
///
/// * `text` - The text.
fn first(text: &str) -> (WordKind, usize) {
    let line = text.find('\n').unwrap_or(text.len());
    let run = |is_in: fn(char) -> bool| text.find(|it| !is_in(it)).unwrap_or(text.len());
    let is_name = |it: char| it.is_alphanumeric() || it == '_';
    if let Some(comment) = text.strip_prefix("--") {
        return (WordKind::Comment, long(comment).map_or(line, |it| it + 2));
    }
    if let Some(size) = long(text) {
        return (WordKind::Text, size);
    }
    match text.chars().next().unwrap_or(' ') {
        quote @ ('"' | '\'') => (WordKind::Text, quoted(&text[..line], quote)),
        first if first.is_ascii_digit() => {
            let is_in = |it: char| it.is_ascii_alphanumeric() || it == '.';
            (WordKind::Number, run(is_in))
        }
        first if is_name(first) => {
            let size = run(is_name);
            match KEYWORDS.contains(&&text[..size]) {
                true => (WordKind::Keyword, size),
                false => (WordKind::Name, size),
            }
        }
        first => (WordKind::Other, first.len_utf8()),
    }
}

/// Size of a text such as `[[text]]` or `[==[text]==]`. `None` if it is not one. One
/// that never ends takes everything.
///
/// # Arguments
///
/// * `text` - What starts with it.
fn long(text: &str) -> Option<usize> {
    let level = text.strip_prefix('[')?.find(|it| it != '=')?;
    let content = text[1 + level..].strip_prefix('[')?;
    let end = format!("]{}]", "=".repeat(level));
    let size = content.find(&end).map(|it| it + end.len());
    Some(size.map_or(text.len(), |size| size + level + 2))
}

/// Size of a text between quotes. One that never ends takes the whole line.
///
/// # Arguments
///
/// * `line` - What starts with it, until the end of the line.
/// * `quote` - The quote.
fn quoted(line: &str, quote: char) -> usize {
    let mut is_escaped = true;
    for (index, letter) in line.char_indices() {
        match letter {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            letter if letter == quote => return index + 1,
            _ => {}
        }
    }
    line.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_cover_the_text() {
        let text = "local a = \"it\\\"s\" -- end\n--[[ two\nlines ]] if x1 >= 0x1F then [=[ ]] ]=]";
        let words = words(text);
        let mut end = 0;
        for word in &words {
            assert_eq!(word.span.start, end);
            end = word.span.end;
        }
        assert_eq!(end, text.len());
        let of = |kind| {
            let words = words.iter().filter(move |word| word.kind == kind);
            words
                .map(|word| &text[word.span.clone()])
                .collect::<Vec<_>>()
        };
        assert_eq!(of(WordKind::Keyword), ["local", "if", "then"]);
        assert_eq!(of(WordKind::Text), ["\"it\\\"s\"", "[=[ ]] ]=]"]);
        assert_eq!(of(WordKind::Comment), ["-- end", "--[[ two\nlines ]]"]);
        assert_eq!(of(WordKind::Number), ["0x1F"]);
        assert_eq!(of(WordKind::Name), ["a", "x1"]);
    }

    #[test]
    fn a_text_that_is_not_closed_ends_with_its_line() {
        for text in ["\"é", "'", "[[ é", "--[[", "[=", "\"\\"] {
            let size: usize = words(text).iter().map(|word| word.span.len()).sum();
            assert_eq!(size, text.len());
        }
    }
}
