//! Looks for a message in all the calls of a script.

use crate::{Call, ExpressionKind, Script, parse};
use network_types::Moment;
use std::ops::Range;

impl Script {
    /// Where the script names a message, apart from its declaration. What blocks show as code
    /// counts too.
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
        let is_name = ExpressionKind::Text(name.to_owned());
        let position = |call: &Call| match Moment::from_function(&call.function) {
            Some(Moment::Receive) => Some(0),
            _ => argument(call),
        };
        let calls = parse::calls(&self.text);
        let names = calls
            .iter()
            .filter_map(|call| call.arguments.get(position(call)?));
        let names = names.filter(|it| it.kind == is_name);
        names.map(|it| it.span.clone()).collect()
    }
}
