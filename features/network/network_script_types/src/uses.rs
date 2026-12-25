//! Looks for a message in all the blocks of a script.

use crate::{Block, BlockKind, Call, Expression, ExpressionKind, Script};
use network_types::Moment;
use std::ops::Range;

impl Script {
    /// Where the blocks name a message, apart from its declaration.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the message.
    /// * `argument` - Tells which argument of a call is the name of a message, counted from 0. `None` if there is none.
    pub fn uses_of_message(
        &self,
        name: &str,
        argument: impl Fn(&Call) -> Option<usize>,
    ) -> Vec<Range<usize>> {
        let mut search = Search {
            name,
            argument: &argument,
            found: Vec::new(),
        };
        self.body.blocks.iter().for_each(|it| search.block(it));
        search.found
    }
}

struct Search<'a> {
    name: &'a str,
    argument: &'a dyn Fn(&Call) -> Option<usize>,
    found: Vec<Range<usize>>,
}

impl Search<'_> {
    /// Looks in a block, and in those inside.
    ///
    /// # Arguments
    ///
    /// * `block` - The block.
    fn block(&mut self, block: &Block) {
        match &block.kind {
            BlockKind::Event {
                moment: Moment::Receive,
                choice: Some(choice),
                ..
            } => self.compare(choice),
            BlockKind::Call(call) => self.call(call),
            BlockKind::Local {
                value: Some(value), ..
            }
            | BlockKind::Assign { value, .. }
            | BlockKind::Each { list: value, .. } => self.value(value),
            BlockKind::Count { from, to, .. } => {
                self.value(from);
                self.value(to);
            }
            BlockKind::If { branches, .. } => {
                branches.iter().for_each(|(value, _)| self.value(value));
            }
            _ => {}
        }
        for body in block.bodies() {
            body.blocks.iter().for_each(|it| self.block(it));
        }
    }

    /// Looks in a call.
    ///
    /// # Arguments
    ///
    /// * `call` - The call.
    fn call(&mut self, call: &Call) {
        if let Some(argument) = (self.argument)(call).and_then(|it| call.arguments.get(it)) {
            self.compare(argument);
        }
        call.arguments.iter().for_each(|it| self.value(it));
    }

    /// Looks in a value.
    ///
    /// # Arguments
    ///
    /// * `value` - The value.
    fn value(&mut self, value: &Expression) {
        match &value.kind {
            ExpressionKind::Call(call) => self.call(call),
            ExpressionKind::Operation { left, right, .. } => {
                self.value(left);
                self.value(right);
            }
            ExpressionKind::Group(inner) => self.value(inner),
            ExpressionKind::Table(fields) => {
                fields.iter().for_each(|(_, value)| self.value(value));
            }
            _ => {}
        }
    }

    /// Adds a value if it is the name of the message.
    ///
    /// # Arguments
    ///
    /// * `value` - The value.
    fn compare(&mut self, value: &Expression) {
        if value.kind == ExpressionKind::Text(self.name.to_owned()) {
            self.found.push(value.span.clone());
        }
    }
}
