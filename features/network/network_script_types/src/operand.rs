//! Which values belong to which operation.

use crate::{Block, BlockKind, Body, Expression, ExpressionKind, Script};
use std::ops::Range;

pub struct Operation {
    pub span: Range<usize>,
    /// Those that are operations too, without parentheses.
    pub operands: Vec<Range<usize>>,
    /// Whether another operation uses its result.
    pub is_operand: bool,
}

/// The operation with this sign. `None` if there is none.
///
/// # Arguments
///
/// * `script` - The script.
/// * `sign` - Where the sign is.
pub fn operation(script: &Script, sign: &Range<usize>) -> Option<Operation> {
    let mut found = None;
    each_value(script.body(), &mut |value, is_operand| {
        if let ExpressionKind::Operation {
            left,
            operator,
            right,
        } = &value.kind
            && operator == sign
        {
            let operands = [left, right].into_iter();
            let operands =
                operands.filter(|it| matches!(it.kind, ExpressionKind::Operation { .. }));
            found = Some(Operation {
                span: value.span.clone(),
                operands: operands.map(|it| it.span.clone()).collect(),
                is_operand,
            });
        }
    });
    found
}

/// Whether an operation uses the value that is there.
///
/// # Arguments
///
/// * `script` - The script.
/// * `span` - Where the value is.
pub fn is_operand(script: &Script, span: &Range<usize>) -> bool {
    let mut found = false;
    each_value(script.body(), &mut |value, is_operand| {
        found |= is_operand && value.span == *span;
    });
    found
}

/// How operations hold each other, whatever their signs and their parentheses. Nothing tells
/// what is inside of the values that are `hidden`.
///
/// # Arguments
///
/// * `script` - The script.
/// * `hidden` - Where these values are.
pub fn structure(script: &Script, hidden: &[Range<usize>]) -> String {
    let mut structure = String::new();
    each_body_value(script.body(), &mut |value| {
        describe(value, hidden, &mut structure);
    });
    structure
}

/// Writes how the operations of a value hold each other.
///
/// # Arguments
///
/// * `value` - The value.
/// * `hidden` - Where the values are whose inside is not told. Each one is written as `?`.
/// * `structure` - Where to write.
fn describe(value: &Expression, hidden: &[Range<usize>], structure: &mut String) {
    if hidden.contains(&value.span) {
        return structure.push('?');
    }
    match &value.kind {
        ExpressionKind::Group(inner) => return describe(inner, hidden, structure),
        ExpressionKind::Operation { .. } => structure.push('o'),
        _ => structure.push('v'),
    }
    structure.push('(');
    for inner in inner_values(value) {
        describe(inner, hidden, structure);
    }
    structure.push(')');
}

/// Calls something for every value, with whether it is an operand.
///
/// # Arguments
///
/// * `body` - Where to look.
/// * `call` - What to do with each value.
fn each_value(body: &Body, call: &mut dyn FnMut(&Expression, bool)) {
    each_body_value(body, &mut |value| visit(value, false, call));
}

/// Calls something for every value that is not inside of another one.
///
/// # Arguments
///
/// * `body` - Where to look.
/// * `call` - What to do with each value.
fn each_body_value(body: &Body, call: &mut dyn FnMut(&Expression)) {
    for block in &body.blocks {
        values_of(block).into_iter().for_each(&mut *call);
        block.bodies().for_each(|body| each_body_value(body, call));
    }
}

/// The values that a block shows, without those of the blocks inside.
///
/// # Arguments
///
/// * `block` - The block.
fn values_of(block: &Block) -> Vec<&Expression> {
    match &block.kind {
        BlockKind::Transport(value) | BlockKind::Rate(value) => vec![value],
        BlockKind::Event { choice, .. } => choice.iter().collect(),
        BlockKind::Call(call) => call.arguments.iter().collect(),
        BlockKind::Local { value, .. } => value.iter().collect(),
        BlockKind::Assign { value, .. } | BlockKind::Each { list: value, .. } => vec![value],
        BlockKind::Count { from, to, .. } => vec![from, to],
        BlockKind::If { branches, .. } => branches.iter().map(|(value, _)| value).collect(),
        BlockKind::Message(_) | BlockKind::Code => Vec::new(),
    }
}

/// Calls something for a value and for those inside.
///
/// # Arguments
///
/// * `value` - The value.
/// * `is_operand` - Whether an operation uses it.
/// * `call` - What to do with each value.
fn visit(value: &Expression, is_operand: bool, call: &mut dyn FnMut(&Expression, bool)) {
    call(value, is_operand);
    let is_operation = matches!(value.kind, ExpressionKind::Operation { .. });
    for inner in inner_values(value) {
        visit(inner, is_operation, call);
    }
}

/// The values just inside of another one.
///
/// # Arguments
///
/// * `value` - The value.
fn inner_values(value: &Expression) -> Vec<&Expression> {
    match &value.kind {
        ExpressionKind::Operation { left, right, .. } => vec![left, right],
        ExpressionKind::Group(inner) => vec![inner],
        ExpressionKind::Call(inner) => inner.arguments.iter().collect(),
        ExpressionKind::Table(fields) => fields.iter().map(|(_, value)| value).collect(),
        _ => Vec::new(),
    }
}
