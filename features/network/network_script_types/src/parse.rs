//! Finds the blocks of a script.

use crate::{Block, BlockKind, Body, Call, Expression, ExpressionKind, WordKind, message, words};
use full_moon::ast::{self, Expression as Lua, Stmt};
use full_moon::node::Node;
use full_moon::tokenizer::{Symbol, TokenReference, TokenType};
use network_types::{Moment, NetworkError};
use std::ops::Range;

/// Of a level, in spaces.
pub const INDENT: usize = 4;

pub fn parse(text: &str) -> Result<Body, NetworkError> {
    let tree = full_moon::parse_fallible(text, full_moon::LuaVersion::lua54());
    if let Some(error) = tree.errors().first() {
        let (start, _) = error.range();
        let message = error.error_message();
        let line = start.line();
        return Err(NetworkError::new(format!("{line}: {message}")));
    }
    let reader = Reader { text };
    Ok(reader.body(tree.ast().nodes(), 0, None))
}

/// Whether a text is one value and nothing else.
pub fn is_value(text: &str) -> bool {
    // It would hide what follows.
    if words(text)
        .iter()
        .any(|word| word.kind == WordKind::Comment)
    {
        return false;
    }
    let tree = full_moon::parse_fallible(
        // Nothing else can be between parentheses, such as a semicolon.
        &format!("return ({text}\n)"),
        full_moon::LuaVersion::lua54(),
    );
    let last = tree.ast().nodes().last_stmt();
    let is_one = match last {
        Some(ast::LastStmt::Return(it)) => {
            let mut values = it.returns().iter();
            matches!(
                (values.next(), values.next()),
                (Some(Lua::Parentheses { .. }), None)
            )
        }
        _ => false,
    };
    is_one && tree.errors().is_empty()
}

/// Whether a value is an operation without parentheses around it.
pub fn is_operation(text: &str) -> bool {
    let tree = full_moon::parse_fallible(&format!("return {text}"), full_moon::LuaVersion::lua54());
    let Some(ast::LastStmt::Return(last)) = tree.ast().nodes().last_stmt() else {
        return false;
    };
    match last.returns().iter().next() {
        Some(Lua::BinaryOperator { .. }) => true,
        Some(value @ Lua::UnaryOperator { .. }) => message::read_signed(value).is_none(),
        _ => false,
    }
}

struct Reader<'a> {
    text: &'a str,
}

/// Without the spaces and the comments around.
pub fn span(node: &impl Node) -> Range<usize> {
    // The last token is not always the farthest: the one of `a[b]` is `b`.
    let ends = node.tokens().filter_map(Node::end_position);
    let start = node.start_position().map_or(0, |it| it.bytes());
    let end = ends.map(|it| it.bytes()).max().unwrap_or(start);
    start..end
}

impl Reader<'_> {
    /// `start` is the end of what comes before the first block. `parent` is where the block
    /// around starts.
    fn body(&self, block: &ast::Block, start: usize, parent: Option<usize>) -> Body {
        let blocks: Vec<_> = block
            .stmts()
            .map(|statement| self.block(span(statement), self.kind(statement)))
            .chain(
                block
                    .last_stmt()
                    .map(|last| self.block(span(last), BlockKind::Code)),
            )
            .collect();
        let own = blocks
            .iter()
            .find_map(|block| self.indent(block.span.start));
        let around = parent.map(|parent| {
            let around = self.indent(parent).unwrap_or_default();
            // As the rest of the file does.
            let has_tabs = around.contains('\t') || self.text.contains("\n\t");
            let level = if has_tabs { "\t" } else { &" ".repeat(INDENT) };
            format!("{around}{level}")
        });
        Body {
            start,
            indent: own.map(str::to_owned).or(around).unwrap_or_default(),
            blocks,
        }
    }

    fn block(&self, span: Range<usize>, kind: BlockKind) -> Block {
        Block {
            comment: self.comment(span.start),
            end: self.comment_after(span.end),
            span,
            kind,
        }
    }

    /// What comes before a place in its line, if it is empty.
    fn indent(&self, place: usize) -> Option<&str> {
        let before = &self.text[self.line_start(place)..place];
        before.trim().is_empty().then_some(before)
    }

    /// The end of the comment that follows a place on its line, or this place.
    fn comment_after(&self, place: usize) -> usize {
        let line = self.text[place..].lines().next().unwrap_or_default();
        let rest = line.trim_start_matches([' ', '\t', ';']);
        match rest.starts_with("--") && !rest.starts_with("--[") {
            true => place + line.len(),
            false => place,
        }
    }

    fn line_start(&self, place: usize) -> usize {
        self.text[..place].rfind('\n').map_or(0, |end| end + 1)
    }

    /// The lines of comment just above a place.
    fn comment(&self, place: usize) -> Option<Range<usize>> {
        let mut start = self.line_start(place);
        if !self.text[start..place].trim().is_empty() {
            return None;
        }
        let end = start.checked_sub(1)?;
        while let Some(before) = start.checked_sub(1) {
            let line_start = self.line_start(before);
            let line = self.text[line_start..before].trim_start();
            // A long comment has several lines, and does not end like the others.
            if !line.starts_with("--") || line.contains(['[', ']']) {
                break;
            }
            start = line_start;
        }
        // One at the top is about the whole script.
        if start == 0 {
            return None;
        }
        let comment = start..end;
        let spaces = self.text.get(comment.clone())?;
        let spaces = spaces.len() - spaces.trim_start().len();
        (comment.start < comment.end).then_some(comment.start + spaces..comment.end)
    }

    fn kind(&self, statement: &Stmt) -> BlockKind {
        let kind = match statement {
            Stmt::FunctionCall(call) => self.call_block(call),
            Stmt::LocalAssignment(local) => {
                let mut names = local.names().iter();
                let mut values = local.expressions().iter();
                let has_attribute = local.attributes().any(|it| it.is_some());
                match (names.next(), names.next(), values.next(), values.next()) {
                    (Some(name), None, value, None) if !has_attribute => Some(BlockKind::Local {
                        name: span(name),
                        value: value.map(|value| self.expression(value)),
                    }),
                    _ => None,
                }
            }
            Stmt::Assignment(assignment) => {
                let mut names = assignment.variables().iter();
                let mut values = assignment.expressions().iter();
                match (names.next(), names.next(), values.next(), values.next()) {
                    (Some(name), None, Some(value), None) => Some(BlockKind::Assign {
                        name: span(name),
                        value: self.expression(value),
                    }),
                    _ => None,
                }
            }
            Stmt::If(content) => Some(self.condition(content)),
            Stmt::NumericFor(content) if content.step().is_none() => Some(BlockKind::Count {
                name: span(content.index_variable()),
                from: self.expression(content.start()),
                to: self.expression(content.end()),
                body: self.inside(content.block(), content.do_token(), content),
            }),
            Stmt::GenericFor(content) => {
                let mut lists = content.expressions().iter();
                match (lists.next(), lists.next()) {
                    (Some(list), None) => Some(BlockKind::Each {
                        names: span(content.names()),
                        list: self.expression(list),
                        body: self.inside(content.block(), content.do_token(), content),
                    }),
                    _ => None,
                }
            }
            _ => None,
        };
        kind.unwrap_or(BlockKind::Code)
    }

    /// What is after a word such as `do`, in the statement `around`.
    fn inside(&self, block: &ast::Block, opening: &TokenReference, around: &impl Node) -> Body {
        self.body(block, span(opening).end, Some(span(around).start))
    }

    fn condition(&self, content: &ast::If) -> BlockKind {
        let first = self.inside(content.block(), content.then_token(), content);
        let mut branches = vec![(self.expression(content.condition()), first)];
        for branch in content.else_if().into_iter().flatten() {
            let body = self.inside(branch.block(), branch.then_token(), content);
            branches.push((self.expression(branch.condition()), body));
        }
        let other = content.else_token().zip(content.else_block());
        BlockKind::If {
            branches,
            other: other.map(|(opening, block)| self.inside(block, opening, content)),
        }
    }

    fn has_comment(&self, part: &Range<usize>) -> bool {
        let words = words(&self.text[part.clone()]);
        words.iter().any(|word| word.kind == WordKind::Comment)
    }

    fn call_block(&self, content: &ast::FunctionCall) -> Option<BlockKind> {
        let (name, arguments) = parts(content)?;
        if let Some(moment) = Moment::from_function(&name) {
            return self.event(moment, &arguments, content);
        }
        let call = self.call(content)?;
        let kind = match (&*name, &*call.arguments) {
            ("transport", [name]) => BlockKind::Transport(name.clone()),
            ("rate", [rate]) => BlockKind::Rate(rate.clone()),
            // The other functions that declare something.
            ("message", _) => {
                // They would be lost.
                let has_comment = self.has_comment(&span(content));
                let message = message::read(&arguments).filter(|_| !has_comment);
                BlockKind::Message(message?)
            }
            _ => BlockKind::Call(call),
        };
        Some(kind)
    }

    fn event(
        &self,
        moment: Moment,
        arguments: &[Lua],
        call: &ast::FunctionCall,
    ) -> Option<BlockKind> {
        let (choice, function) = match (moment.choice(), arguments) {
            (Some(_), [choice, Lua::Function(function)]) => (Some(choice), function),
            (None, [Lua::Function(function)]) => (None, function),
            _ => return None,
        };
        let body = function.body();
        let (_, opening) = body.parameters_parentheses().tokens();
        Some(BlockKind::Event {
            moment,
            choice: choice.map(|choice| self.expression(choice)),
            parameters: body
                .parameters()
                .iter()
                .map(|it| it.to_string().trim().to_owned())
                .collect(),
            body: self.inside(body.block(), opening, call),
        })
    }

    /// `None` for one that is not simple, such as `a.b()`.
    fn call(&self, call: &ast::FunctionCall) -> Option<Call> {
        let (function, arguments) = parts(call)?;
        let place = span(call);
        let has_parentheses = self.text[place.clone()].ends_with(')');
        Some(Call {
            function,
            arguments: arguments.iter().map(|it| self.expression(it)).collect(),
            end: has_parentheses.then(|| place.end - 1),
        })
    }

    fn expression(&self, expression: &Lua) -> Expression {
        let kind = match expression {
            Lua::String(token) => message::read_text(token).map(ExpressionKind::Text),
            Lua::Number(token) => message::read_number(token).map(ExpressionKind::Number),
            Lua::Symbol(token) => match token.token_type() {
                TokenType::Symbol { symbol } if *symbol == Symbol::True => {
                    Some(ExpressionKind::Bool(true))
                }
                TokenType::Symbol { symbol } if *symbol == Symbol::False => {
                    Some(ExpressionKind::Bool(false))
                }
                _ => None,
            },
            Lua::UnaryOperator { .. } => {
                message::read_signed(expression).map(ExpressionKind::Number)
            }
            Lua::FunctionCall(call) => self.call(call).map(ExpressionKind::Call),
            Lua::BinaryOperator { lhs, binop, rhs } => Some(ExpressionKind::Operation {
                left: Box::new(self.expression(lhs)),
                operator: span(binop),
                right: Box::new(self.expression(rhs)),
            }),
            Lua::Parentheses { expression, .. } => {
                Some(ExpressionKind::Group(Box::new(self.expression(expression))))
            }
            Lua::TableConstructor(table) => self.table(table).map(ExpressionKind::Table),
            _ => None,
        };
        Expression {
            span: span(expression),
            kind: kind.unwrap_or(ExpressionKind::Code),
        }
    }

    /// `None` if there is something else than names, or a comment that would be lost.
    fn table(&self, table: &ast::TableConstructor) -> Option<Vec<(String, Expression)>> {
        if self.has_comment(&span(table)) {
            return None;
        }
        let fields = table.fields().iter().map(|field| match field {
            ast::Field::NameKey { key, value, .. } => {
                Some((key.token().to_string(), self.expression(value)))
            }
            _ => None,
        });
        fields.collect()
    }
}

/// The name of a function and its arguments. `None` for one that is not simple.
fn parts(call: &ast::FunctionCall) -> Option<(String, Vec<Lua>)> {
    let ast::Prefix::Name(name) = call.prefix() else {
        return None;
    };
    let mut suffixes = call.suffixes();
    let (Some(ast::Suffix::Call(ast::Call::AnonymousCall(arguments))), None) =
        (suffixes.next(), suffixes.next())
    else {
        return None;
    };
    let arguments = match &**arguments {
        ast::FunctionArgs::Parentheses { arguments, .. } => arguments.iter().cloned().collect(),
        // `transport "udp"`
        ast::FunctionArgs::String(text) => vec![Lua::String(text.clone())],
        ast::FunctionArgs::TableConstructor(table) => vec![Lua::TableConstructor(table.clone())],
        _ => return None,
    };
    Some((name.token().to_string(), arguments))
}
