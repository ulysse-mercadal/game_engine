/// What the user should know, oldest first.
#[derive(Default)]
pub struct Messages {
    all: Vec<Message>,
}

pub struct Message {
    pub text: String,
    /// How many times in a row.
    pub count: usize,
}

const MAX_LENGTH: usize = 200;

impl Messages {
    pub fn add(&mut self, text: impl Into<String>) {
        let text = text.into();
        if let Some(last) = self.all.last_mut().filter(|last| last.text == text) {
            last.count += 1;
            return;
        }
        if self.all.len() == MAX_LENGTH {
            self.all.remove(0);
        }
        self.all.push(Message { text, count: 1 });
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Message> {
        self.all.iter()
    }

    pub fn clear(&mut self) {
        self.all.clear();
    }
}

impl std::fmt::Display for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.count {
            1 => write!(f, "{}", self.text),
            count => write!(f, "{} ({count} times)", self.text),
        }
    }
}
