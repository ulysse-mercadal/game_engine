use crate::Side;
use std::collections::BTreeMap;

/// What games send to each other. It is declared by a script.
#[derive(Clone, Debug, PartialEq)]
pub struct Protocol {
    /// Id of a [`Transport`](crate::Transport).
    pub transport: String,
    /// How many times per second games send what they have to.
    pub rate: f64,
    pub messages: Vec<Message>,
}

impl Default for Protocol {
    fn default() -> Self {
        Self {
            transport: "udp".to_owned(),
            rate: 30.0,
            messages: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub name: String,
    pub sender: Sender,
    /// Sent again until it arrives.
    pub is_reliable: bool,
    /// Never given after one that was sent later. If it is not reliable, those that come too
    /// late are forgotten.
    pub is_ordered: bool,
    pub fields: Vec<Field>,
}

/// Who may send a message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sender {
    Client,
    Server,
    #[default]
    Any,
}

impl Sender {
    pub const ALL: [Self; 3] = [Self::Client, Self::Server, Self::Any];

    /// In scripts.
    pub fn name(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Server => "server",
            Self::Any => "any",
        }
    }

    /// The sender that has this name in scripts. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `name` - The name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|sender| sender.name() == name)
    }

    /// Whether a side may send such a message.
    ///
    /// # Arguments
    ///
    /// * `side` - The side.
    pub fn allows(self, side: Side) -> bool {
        match self {
            Self::Client => side == Side::Client,
            Self::Server => side == Side::Server,
            Self::Any => true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub name: String,
    /// Id of a [`FieldKind`](crate::FieldKind).
    pub kind: String,
    /// Those of its kind.
    pub options: BTreeMap<String, f64>,
}

impl Protocol {
    /// A message, with its place in the protocol. `None` if there is none with this
    /// name.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the message.
    pub fn message(&self, name: &str) -> Option<(usize, &Message)> {
        let mut messages = self.messages.iter().enumerate();
        messages.find(|(_, message)| message.name == name)
    }

    /// Two games can only understand each other if they have the same. It only depends on
    /// what is sent, and not on what is done with it.
    ///
    /// This is FNV-1a, which is the same on every machine. The end of each text counts,
    /// or "ab" and "c" would be the same as "a" and "bc".
    pub fn digest(&self) -> u64 {
        let mut digest = 0xcbf2_9ce4_8422_2325_u64;
        let mut add = |bytes: &[u8]| {
            for byte in bytes.iter().chain(&[0xff]) {
                digest = (digest ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
            }
        };
        for message in &self.messages {
            add(message.name.as_bytes());
            add(message.sender.name().as_bytes());
            let delivery = [message.is_reliable, message.is_ordered].map(u8::from);
            add(&delivery);
            for field in &message.fields {
                add(field.name.as_bytes());
                add(field.kind.as_bytes());
                for (option, value) in &field.options {
                    add(option.as_bytes());
                    add(&value.to_le_bytes());
                }
            }
            add(&[]);
        }
        digest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A protocol with one message, which has one field.
    ///
    /// # Arguments
    ///
    /// * `names` - Names of the message and of its field.
    fn protocol(names: [&str; 2]) -> Protocol {
        let field = Field {
            name: names[1].to_owned(),
            kind: "f32".to_owned(),
            options: BTreeMap::new(),
        };
        let message = Message {
            name: names[0].to_owned(),
            sender: Sender::Any,
            is_reliable: false,
            is_ordered: false,
            fields: vec![field],
        };
        Protocol {
            messages: vec![message],
            ..Protocol::default()
        }
    }

    #[test]
    fn a_digest_changes_with_what_is_sent() {
        let base = protocol(["ab", "c"]);
        assert_ne!(base.digest(), protocol(["a", "bc"]).digest());
        let mut faster = base.clone();
        faster.rate = 60.0;
        assert_eq!(base.digest(), faster.digest());
        let mut reliable = base.clone();
        reliable.messages[0].is_reliable = true;
        assert_ne!(base.digest(), reliable.digest());
        let mut smaller = base.clone();
        let options = &mut smaller.messages[0].fields[0].options;
        options.insert("bits".to_owned(), 8.0);
        assert_ne!(base.digest(), smaller.digest());
    }
}
