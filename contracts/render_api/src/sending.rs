/// What extractors send to the card for an image. Sending much at once stops the picture for a
/// while, so a renderer can spread it over several images.
#[derive(Clone, Debug, Default)]
pub struct Sending {
    /// In bytes.
    limit: Option<u64>,
    sent: u64,
    is_waiting: bool,
}

impl Sending {
    /// Starts with nothing sent.
    ///
    /// # Arguments
    ///
    /// * `limit` - How many bytes to send for each image. Without one, everything is sent at once.
    pub fn new(limit: Option<u64>) -> Self {
        Self {
            limit,
            ..Self::default()
        }
    }

    /// Whether to send this many bytes now. If not, ask again for the next image. Something
    /// always goes, however large it is.
    ///
    /// # Arguments
    ///
    /// * `bytes` - How many bytes there are to send.
    pub fn allows(&mut self, bytes: u64) -> bool {
        let total = self.sent.saturating_add(bytes);
        let is_allowed =
            bytes == 0 || self.sent == 0 || self.limit.is_none_or(|limit| total <= limit);
        match is_allowed {
            true => self.sent = total,
            false => self.is_waiting = true,
        }
        is_allowed
    }

    /// Whether something was left for the next images.
    pub fn is_waiting(&self) -> bool {
        self.is_waiting
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_over_the_limit_waits() {
        let mut sending = Sending::new(Some(10));
        assert!(sending.allows(6) && sending.allows(4) && !sending.is_waiting());
        assert!(!sending.allows(1) && sending.is_waiting());
    }

    #[test]
    fn something_always_goes() {
        let mut sending = Sending::new(Some(10));
        assert!(sending.allows(50) && !sending.allows(1) && sending.allows(0));
        let mut unlimited = Sending::default();
        assert!(unlimited.allows(50) && unlimited.allows(50) && !unlimited.is_waiting());
    }
}
