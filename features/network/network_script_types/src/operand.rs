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

/// The operation with this sign.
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
pub fn is_operand(script: &Script, span: &Range<usize>) -> bool {
    let mut found = false;
    each_value(script.body(), &mut |value, is_operand| {
        found |= is_operand && value.span == *span;
    });
    found
}

/// How operations hold each other, whatever their signs.
pub fn structure(script: &Script) -> String {
    let mut structure = String::new();
    each_value(script.body(), &mut |value, is_operand| {
        // Each value comes before those that it holds.
        let is_operation = matches!(value.kind, ExpressionKind::Operation { .. });
        structure.push(match (is_operand, is_operation) {
            (true, true) => 'o',
            (true, false) => 'v',
            (false, true) => 'O',
            (false, false) => 'V',
        });
    });
    structure
}

/// Calls something for every value, with whether it is an operand.
fn each_value(body: &Body, call: &mut dyn FnMut(&Expression, bool)) {
    for block in &body.blocks {
        for value in values_of(block) {
            visit(value, false, call);
        }
        block.bodies().for_each(|body| each_value(body, call));
    }
}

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

fn visit(value: &Expression, is_operand: bool, call: &mut dyn FnMut(&Expression, bool)) {
    call(value, is_operand);
    match &value.kind {
        ExpressionKind::Operation { left, right, .. } => {
            visit(left, true, call);
            visit(right, true, call);
        }
        ExpressionKind::Group(inner) => visit(inner, false, call),
        ExpressionKind::Call(inner) => {
            inner.arguments.iter().for_each(|it| visit(it, false, call));
        }
        ExpressionKind::Table(fields) => {
            fields.iter().for_each(|(_, it)| visit(it, false, call));
        }
        _ => {}
    }
}
