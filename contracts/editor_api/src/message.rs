use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Information,
    Warning,
    Error,
}

/// Something that the user should know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub level: Level,
    pub text: String,
    /// What it comes from, in a word.
    pub source: String,
    /// When it was last sent.
    pub time: SystemTime,
    /// How many times it was sent.
    pub count: usize,
}

/// What happened since the editor started, oldest first.
#[derive(Default)]
pub struct Messages {
    all: Vec<Message>,
}

/// The oldest messages are forgotten past this many.
const MAX_LENGTH: usize = 200;

impl Messages {
    /// Adds a message. The same one again only changes its count and its time.
    ///
    /// # Arguments
    ///
    /// * `level` - How serious it is.
    /// * `source` - What it comes from.
    /// * `text` - What it says.
    pub fn add(&mut self, level: Level, source: impl Into<String>, text: impl Into<String>) {
        let (source, text) = (source.into(), text.into());
        let is_same =
            |old: &Message| old.level == level && old.source == source && old.text == text;
        let same = self.all.iter().position(is_same);
        let count = same.map_or(0, |index| self.all.remove(index).count);
        if self.all.len() == MAX_LENGTH {
            self.all.remove(0);
        }
        self.all.push(Message {
            level,
            text,
            source,
            time: SystemTime::now(),
            count: count + 1,
        });
    }

    /// The messages, the oldest first.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Message> {
        self.all.iter()
    }

    /// How many different messages have this level.
    ///
    /// # Arguments
    ///
    /// * `level` - The level.
    pub fn count(&self, level: Level) -> usize {
        self.iter().filter(|it| it.level == level).count()
    }

    /// Removes every message.
    pub fn clear(&mut self) {
        self.all.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_sent_again_comes_back_as_the_last_one() {
        let mut messages = Messages::default();
        messages.add(Level::Error, "test", "one");
        messages.add(Level::Error, "test", "two");
        messages.add(Level::Warning, "test", "one");
        messages.add(Level::Error, "test", "one");
        let all: Vec<_> = messages.iter().map(|it| (&*it.text, it.count)).collect();
        assert_eq!(all, [("two", 1), ("one", 1), ("one", 2)]);
        assert_eq!(messages.count(Level::Error), 2);
    }
}
