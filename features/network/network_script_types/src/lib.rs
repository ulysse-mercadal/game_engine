//! Shows the script of a protocol as blocks, and changes it block by block.
//!
//! The text of the script is all there is: blocks only tell where things are in it. What is
//! not changed keeps its comments and its layout, and what blocks cannot show is shown as
//! code.

mod edit;
mod message;
mod operand;
mod parse;
mod part;
mod uses;
mod words;

pub use edit::Edit;
pub use message::{message_text, text_literal};
pub use words::{Word, WordKind, is_name, words};

use network_types::{Message, Moment, NetworkError};
use std::ops::Range;

/// A script that is valid Lua, and its blocks.
#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    text: String,
    body: Body,
    /// Names of the messages, even of those that blocks show as code.
    declared: Vec<String>,
}

/// Blocks that follow each other: a whole script, or what is inside of a block.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    /// Where the first block can go.
    start: usize,
    /// What comes before each line.
    indent: String,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub span: Range<usize>,
    /// The comments just above, which move with the block.
    pub comment: Option<Range<usize>>,
    /// After the one on the same line, which moves with it too.
    end: usize,
    pub kind: BlockKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BlockKind {
    Transport(Expression),
    Rate(Expression),
    Message(Message),
    /// `on_tick("server", function() ... end)`
    Event {
        moment: Moment,
        choice: Option<Expression>,
        /// Names of what the event gives.
        parameters: Vec<String>,
        body: Body,
    },
    Call(Call),
    /// `local name = value`
    Local {
        name: Range<usize>,
        value: Option<Expression>,
    },
    /// `name = value`
    Assign {
        name: Range<usize>,
        value: Expression,
    },
    If {
        /// The condition of the first is after `if`, and those of the others after `elseif`.
        branches: Vec<(Expression, Body)>,
        other: Option<Body>,
    },
    /// `for name = from, to do`
    Count {
        name: Range<usize>,
        from: Expression,
        to: Expression,
        body: Body,
    },
    /// `for names in list do`
    Each {
        names: Range<usize>,
        list: Expression,
        body: Body,
    },
    /// Anything else.
    Code,
}

/// `name(arguments)`
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub function: String,
    pub arguments: Vec<Expression>,
    /// Where another argument would go. `None` if it is written without parentheses.
    pub end: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expression {
    pub span: Range<usize>,
    pub kind: ExpressionKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExpressionKind {
    /// A text without anything special in it.
    Text(String),
    Number(f64),
    Bool(bool),
    Call(Call),
    /// `left operator right`
    Operation {
        left: Box<Expression>,
        operator: Range<usize>,
        right: Box<Expression>,
    },
    /// Between parentheses.
    Group(Box<Expression>),
    /// `{ name = value }`
    Table(Vec<(String, Expression)>),
    /// Anything else, such as the name of a variable.
    Code,
}

/// Leads to a block: its position, then for each level the position of the body in the block
/// above and its own.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Path {
    /// Position of the body in its block, and of the block that has it.
    parents: Vec<(usize, usize)>,
    /// In its body.
    pub index: usize,
}

impl Path {
    /// A place in the script itself.
    ///
    /// # Arguments
    ///
    /// * `index` - How many blocks are before it.
    pub fn top(index: usize) -> Self {
        Self {
            parents: Vec::new(),
            index,
        }
    }

    /// A place in one of the bodies of this block, see [`Block::bodies`].
    ///
    /// # Arguments
    ///
    /// * `body` - Which body of the block.
    /// * `index` - How many blocks are before it in this body.
    pub fn inside(&self, body: usize, index: usize) -> Self {
        let mut parents = self.parents.clone();
        parents.push((self.index, body));
        Self { parents, index }
    }

    /// The same place, further in the same body.
    ///
    /// # Arguments
    ///
    /// * `count` - How many blocks further.
    pub fn after(&self, count: usize) -> Self {
        Self {
            parents: self.parents.clone(),
            index: self.index + count,
        }
    }

    /// Whether it is this block, or in it.
    ///
    /// # Arguments
    ///
    /// * `block` - The block.
    pub fn is_in(&self, block: &Self) -> bool {
        let depth = block.parents.len();
        if !self.parents.starts_with(&block.parents) {
            return false;
        }
        let index = self.parents.get(depth).map_or(self.index, |(it, _)| *it);
        index == block.index
    }
}

impl Script {
    /// Reads a script.
    ///
    /// # Arguments
    ///
    /// * `text` - Text of the script.
    ///
    /// # Errors
    ///
    /// Fails if it is not valid Lua, and tells the line.
    pub fn parse(text: impl Into<String>) -> Result<Self, NetworkError> {
        let text = text.into();
        let (body, calls) = parse::parse(&text)?;
        let declared = uses::declared(&calls);
        Ok(Self {
            text,
            body,
            declared,
        })
    }

    /// The text of the script.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The blocks of the script.
    pub fn body(&self) -> &Body {
        &self.body
    }

    /// The text of a part.
    ///
    /// # Arguments
    ///
    /// * `span` - Where it is.
    ///
    /// # Panics
    ///
    /// Panics if the part is not in the text.
    pub fn part(&self, span: &Range<usize>) -> &str {
        &self.text[span.clone()]
    }

    /// The body where a place is. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `path` - The place.
    pub fn body_at(&self, path: &Path) -> Option<&Body> {
        let mut body = &self.body;
        for (block, inside) in &path.parents {
            body = body.blocks.get(*block)?.bodies().nth(*inside)?;
        }
        Some(body)
    }

    /// The block at a place. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `path` - The place.
    pub fn block(&self, path: &Path) -> Option<&Block> {
        self.body_at(path)?.blocks.get(path.index)
    }

    /// The names of the messages that are declared, even of those that blocks show as code. A name
    /// is there as many times as it is declared.
    pub fn declared_names(&self) -> &[String] {
        &self.declared
    }

    /// The messages that are declared, without those that blocks show as code.
    pub fn messages(&self) -> impl Iterator<Item = &Message> {
        let blocks = self.body.blocks.iter();
        blocks.filter_map(|block| match &block.kind {
            BlockKind::Message(message) => Some(message),
            _ => None,
        })
    }

    /// The variables of the whole script, by name.
    pub fn variables(&self) -> impl Iterator<Item = &str> {
        let blocks = self.body.blocks.iter();
        blocks.filter_map(|block| match &block.kind {
            BlockKind::Local { name, .. } => Some(self.part(name)),
            _ => None,
        })
    }
}

impl Body {
    /// What comes before the lines of the block that holds it.
    fn around(&self) -> &str {
        let unit = match self.indent.strip_suffix('\t') {
            Some(around) => return around,
            None => self.indent.len().min(parse::INDENT),
        };
        &self.indent[unit..]
    }
}

impl Block {
    /// Those that it holds, in order.
    pub fn bodies(&self) -> impl Iterator<Item = &Body> {
        let (first, others): (Option<&Body>, &[(Expression, Body)]) = match &self.kind {
            BlockKind::Event { body, .. }
            | BlockKind::Count { body, .. }
            | BlockKind::Each { body, .. } => (Some(body), &[]),
            BlockKind::If { branches, other } => (other.as_ref(), branches),
            _ => (None, &[]),
        };
        others.iter().map(|(_, body)| body).chain(first)
    }

    /// With its comments.
    fn whole(&self) -> Range<usize> {
        let start = self.comment.as_ref().map_or(self.span.start, |it| it.start);
        start..self.end
    }
}
