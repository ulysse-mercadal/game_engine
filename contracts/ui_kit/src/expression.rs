/// Value of a text such as `800 * 1.5` or `-(1 + 2) / 4`. `None` if it means nothing.
pub fn evaluate(text: &str) -> Option<f64> {
    let mut parser = Parser {
        rest: text.trim(),
        depth: 0,
    };
    let value = parser.sum()?;
    parser.rest.is_empty().then_some(value)
}

/// Deeper texts are refused, they would fill the stack.
const MAX_DEPTH: usize = 64;

struct Parser<'a> {
    /// Never starts with a space.
    rest: &'a str,
    depth: usize,
}

impl Parser<'_> {
    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        loop {
            if self.take('+') {
                value += self.product()?;
            } else if self.take('-') {
                value -= self.product()?;
            } else {
                return Some(value);
            }
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.signed()?;
        loop {
            if self.take('*') {
                value *= self.signed()?;
            } else if self.take('/') {
                value /= self.signed()?;
            } else {
                return Some(value);
            }
        }
    }

    fn signed(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        let value = if self.take('-') {
            -self.signed()?
        } else if self.take('(') {
            let value = self.sum()?;
            self.take(')').then_some(value)?
        } else {
            self.number()?
        };
        self.depth -= 1;
        Some(value)
    }

    /// The decimal separator can be a comma, as some keyboards write.
    fn number(&mut self) -> Option<f64> {
        if let Some(rest) = self.rest.strip_prefix("inf") {
            self.rest = rest.trim_start();
            return Some(f64::INFINITY);
        }
        let is_part = |letter: char| letter.is_ascii_digit() || letter == '.' || letter == ',';
        let end = self.rest.find(|letter| !is_part(letter));
        let (number, rest) = self.rest.split_at(end.unwrap_or(self.rest.len()));
        let value = number.replace(',', ".").parse().ok()?;
        self.rest = rest.trim_start();
        Some(value)
    }

    fn take(&mut self, symbol: char) -> bool {
        let rest = self.rest.strip_prefix(symbol);
        self.rest = rest.map_or(self.rest, str::trim_start);
        rest.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::evaluate;

    #[test]
    fn operations_follow_the_usual_order() {
        assert_eq!(evaluate("800 * 1.5"), Some(1200.0));
        assert_eq!(evaluate(" 1 + 2*3 - 4/2 "), Some(5.0));
        assert_eq!(evaluate("-(1 + 2) * -2"), Some(6.0));
        assert_eq!(evaluate("8 / 2 / 2"), Some(2.0));
        assert_eq!(evaluate("0,25"), Some(0.25));
        assert_eq!(evaluate("-inf"), Some(f64::NEG_INFINITY));
    }

    #[test]
    fn a_text_that_means_nothing_is_refused() {
        for text in ["", "1 +", "(1", "1)", "two", "1 2", "1.2.3"] {
            assert_eq!(evaluate(text), None, "{text}");
        }
        assert_eq!(evaluate(&"(".repeat(100_000)), None);
    }
}
