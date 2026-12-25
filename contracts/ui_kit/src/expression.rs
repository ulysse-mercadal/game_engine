/// Value of a text such as `800 * 1.5` or `-(1 + 2) / 4`. `None` if it means nothing, as `0/0`.
///
/// # Arguments
///
/// * `text` - What the user wrote.
pub fn evaluate(text: &str) -> Option<f64> {
    let mut parser = Parser {
        rest: text.trim(),
        depth: 0,
    };
    let value = parser.sum()?;
    (parser.rest.is_empty() && !value.is_nan()).then_some(value)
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
        } else if self.take('+') {
            self.signed()?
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
        let (number, rest) = self.rest.split_at(number_length(self.rest));
        let value = number.replace(',', ".").parse().ok()?;
        self.rest = rest.trim_start();
        Some(value)
    }

    /// Goes past a symbol and the spaces after it. Returns whether it was there.
    ///
    /// # Arguments
    ///
    /// * `symbol` - The symbol to look for.
    fn take(&mut self, symbol: char) -> bool {
        let rest = self.rest.strip_prefix(symbol);
        self.rest = rest.map_or(self.rest, str::trim_start);
        rest.is_some()
    }
}

/// Length of the number at the start of a text, with its exponent.
///
/// # Arguments
///
/// * `text` - What is left to read.
fn number_length(text: &str) -> usize {
    let until = |start: usize, is_part: fn(char) -> bool| {
        let end = text[start..].find(|letter| !is_part(letter));
        end.map_or(text.len(), |end| start + end)
    };
    let digits = until(0, |letter| matches!(letter, '0'..='9' | '.' | ','));
    let Some(exponent) = text[digits..].strip_prefix(['e', 'E']) else {
        return digits;
    };
    let has_sign = exponent.starts_with(['+', '-']);
    let start = digits + 1 + usize::from(has_sign);
    let end = until(start, |letter| letter.is_ascii_digit());
    if end == start { digits } else { end }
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
        assert_eq!(evaluate("+5"), Some(5.0));
        assert_eq!(evaluate("1e3 + 2.5E-1"), Some(1000.25));
        assert_eq!(evaluate("-inf"), Some(f64::NEG_INFINITY));
    }

    #[test]
    fn a_text_that_means_nothing_is_refused() {
        for text in [
            "", "1 +", "(1", "1)", "two", "1 2", "1.2.3", "1e", "2e+", "1é",
        ] {
            assert_eq!(evaluate(text), None, "{text}");
        }
        assert_eq!(evaluate(&"(".repeat(100_000)), None);
    }

    #[test]
    fn what_is_not_a_number_is_refused() {
        for text in ["0/0", "inf - inf", "0 * inf", "inf / inf"] {
            assert_eq!(evaluate(text), None, "{text}");
        }
    }
}
