use crate::Problem;
use crate::functions::Function;
use proc_macro2::Span;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{ExprForLoop, ExprIf, ExprLoop, ExprMatch, ExprWhile, Item};

/// How many conditions and loops can be inside each other.
pub const DEEPEST: usize = 3;

/// Finds the first place of a function that is inside too many conditions and loops.
///
/// # Arguments
///
/// * `function` - The function to check.
pub fn check(function: &Function<'_>) -> Option<Problem> {
    let mut depth = Depth::default();
    depth.visit_block(function.body?);
    let place = depth.too_deep?;
    Some(Problem {
        line: place.start().line,
        message: message(&function.signature.ident.to_string()),
    })
}

/// What to say about a function that goes too deep.
///
/// # Arguments
///
/// * `function` - Name of the function.
pub fn message(function: &str) -> String {
    format!("`{function}` has more than {DEEPEST} conditions and loops inside each other")
}

/// Counts the conditions and loops around the code it goes through.
#[derive(Default)]
struct Depth {
    current: usize,
    too_deep: Option<Span>,
}

impl Depth {
    /// Goes one level deeper.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the condition or the loop is.
    /// * `inside` - Goes through what it contains.
    fn enter(&mut self, place: Span, inside: impl FnOnce(&mut Self)) {
        self.current += 1;
        if self.current > DEEPEST {
            self.too_deep.get_or_insert(place);
        }
        inside(self);
        self.current -= 1;
    }
}

impl<'ast> Visit<'ast> for Depth {
    /// An `else if` is on the same level as its `if`.
    fn visit_expr_if(&mut self, condition: &'ast ExprIf) {
        self.enter(condition.span(), |depth| {
            depth.visit_expr(&condition.cond);
            depth.visit_block(&condition.then_branch);
        });
        match &condition.else_branch {
            Some((_, other)) if matches!(**other, syn::Expr::If(_)) => self.visit_expr(other),
            Some((_, other)) => self.enter(other.span(), |depth| depth.visit_expr(other)),
            None => {}
        }
    }

    fn visit_expr_match(&mut self, choice: &'ast ExprMatch) {
        self.visit_expr(&choice.expr);
        self.enter(choice.span(), |depth| {
            choice.arms.iter().for_each(|arm| depth.visit_arm(arm));
        });
    }

    fn visit_expr_for_loop(&mut self, repeated: &'ast ExprForLoop) {
        self.visit_expr(&repeated.expr);
        self.enter(repeated.span(), |depth| depth.visit_block(&repeated.body));
    }

    fn visit_expr_while(&mut self, repeated: &'ast ExprWhile) {
        self.enter(repeated.span(), |depth| {
            visit::visit_expr_while(depth, repeated)
        });
    }

    fn visit_expr_loop(&mut self, repeated: &'ast ExprLoop) {
        self.enter(repeated.span(), |depth| {
            visit::visit_expr_loop(depth, repeated)
        });
    }

    /// Functions inside this one are checked on their own.
    fn visit_item(&mut self, _item: &'ast Item) {}
}
