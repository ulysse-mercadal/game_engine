//! What games say to each other apart from the messages of the protocol.

use network_types::{BitReader, BitWriter, NetworkError};

/// Starts the first packet, to leave out what comes from another program. It changes with the
/// format of packets.
const SIGNATURE: u64 = 0x6e65_7403;

/// Each one is sent with a token. It is a number that the server chose for this client, so that
/// nobody else can speak in its place.
#[derive(Clone, Debug, PartialEq)]
pub enum Packet {
    /// A client wants to play, with the protocol that has this digest. Its token is 0 until
    /// the server gave one.
    Hello(Hello),
    /// Gives its token to a client, which has to say hello again with it. It proves that the
    /// client is really at its address.
    Token,
    /// It is accepted, as this player.
    Welcome(u32),
    Refused(Refusal),
    /// See [`Connection`](crate::connection::Connection).
    Data(Data),
    Goodbye,
    /// The server starts again with another protocol. The client can come back.
    Restart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hello {
    pub digest: u64,
    /// The player that the client would like to be, or 0.
    pub wanted: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    OtherProtocol,
    Full,
}

impl Refusal {
    /// The reason, for the player.
    pub fn text(self) -> &'static str {
        match self {
            Self::OtherProtocol => "the server has another version of the protocol",
            Self::Full => "the server is full",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Data {
    pub number: u32,
    pub answer: Option<Answer>,
    pub messages: Vec<SentMessage>,
}

/// Tells which packets arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The highest number.
    pub last: u32,
    /// One bit for each of the 64 that come before.
    pub before: u64,
    /// How long ago the last one arrived, in milliseconds.
    pub held: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SentMessage {
    /// Position in the protocol.
    pub message: usize,
    /// Among those of the same kind. 0 if nobody needs it.
    pub number: u32,
    pub body: Vec<u8>,
}

impl Packet {
    fn kind(&self) -> u64 {
        match self {
            Self::Hello(_) => 0,
            Self::Welcome(_) => 1,
            Self::Refused(_) => 2,
            Self::Data(_) => 3,
            Self::Goodbye => 4,
            Self::Token => 5,
            Self::Restart => 6,
        }
    }

    /// Writes the packet.
    ///
    /// # Arguments
    ///
    /// * `token` - The token of the link, which proves who sends it.
    pub fn write(&self, token: u64) -> Vec<u8> {
        let mut writer = BitWriter::default();
        writer.write(self.kind(), 8);
        writer.write(token, 64);
        match self {
            Self::Hello(hello) => {
                writer.write(SIGNATURE, 32);
                writer.write(hello.digest, 64);
                writer.write_small(u64::from(hello.wanted));
            }
            Self::Welcome(player) => {
                writer.write_small(u64::from(*player));
            }
            Self::Refused(refusal) => {
                writer.write(u64::from(*refusal == Refusal::Full), 8);
            }
            Self::Data(data) => data.write(&mut writer),
            Self::Goodbye | Self::Token | Self::Restart => {}
        }
        writer.finish()
    }

    /// Reads a packet, and returns it after its token. The bytes can come from anyone.
    ///
    /// # Arguments
    ///
    /// * `bytes` - What arrived.
    ///
    /// # Errors
    ///
    /// Fails if the bytes are not a packet, or if some are left after it.
    pub fn read(bytes: &[u8]) -> Result<(u64, Self), NetworkError> {
        let wrong = || NetworkError::new("a packet makes no sense");
        let mut reader = BitReader::new(bytes);
        let kind = reader.read(8)?;
        let token = reader.read(64)?;
        let packet = match kind {
            0 if reader.read(32)? == SIGNATURE => Self::Hello(Hello {
                digest: reader.read(64)?,
                wanted: small(&mut reader)?,
            }),
            1 => Self::Welcome(small(&mut reader)?),
            2 => Self::Refused(match reader.read(8)? {
                0 => Refusal::OtherProtocol,
                _ => Refusal::Full,
            }),
            3 => Self::Data(Data::read(&mut reader)?),
            4 => Self::Goodbye,
            5 => Self::Token,
            6 => Self::Restart,
            _ => return Err(wrong()),
        };
        match reader.remaining() {
            0 => Ok((token, packet)),
            _ => Err(wrong()),
        }
    }
}

impl Data {
    /// Writes the content of the packet.
    ///
    /// # Arguments
    ///
    /// * `writer` - Where to write.
    fn write(&self, writer: &mut BitWriter) {
        writer.write_small(u64::from(self.number));
        writer.write(u64::from(self.answer.is_some()), 8);
        if let Some(answer) = self.answer {
            writer.write_small(u64::from(answer.last));
            writer.write(answer.before, 64);
            writer.write_small(u64::from(answer.held));
        }
        for message in &self.messages {
            writer.write_small(message.message as u64);
            writer.write_small(u64::from(message.number));
            writer.write_bytes(&message.body);
        }
    }

    /// Reads what [`Self::write`] wrote.
    ///
    /// # Arguments
    ///
    /// * `reader` - Where to read.
    fn read(reader: &mut BitReader) -> Result<Self, NetworkError> {
        let number = small(reader)?;
        let answer = match reader.read(8)? {
            0 => None,
            _ => Some(Answer {
                last: small(reader)?,
                before: reader.read(64)?,
                held: small(reader)?,
            }),
        };
        let mut messages = Vec::new();
        while reader.remaining() > 0 {
            messages.push(SentMessage {
                message: small(reader)? as usize,
                number: small(reader)?,
                body: reader.read_bytes()?,
            });
        }
        Ok(Self {
            number,
            answer,
            messages,
        })
    }
}

/// A number of at most 32 bits.
///
/// # Arguments
///
/// * `reader` - Where to read.
fn small(reader: &mut BitReader) -> Result<u32, NetworkError> {
    let number = reader.read_small()?.try_into();
    number.map_err(|_| NetworkError::new("a number is too large"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: u64 = u64::MAX - 7;

    fn packets() -> Vec<Packet> {
        let message = |number| SentMessage {
            message: 2,
            number,
            body: vec![7; 200],
        };
        let answer = Answer {
            last: 299,
            before: 0b101,
            held: 12,
        };
        vec![
            Packet::Hello(Hello {
                digest: u64::MAX - 1,
                wanted: 2,
            }),
            Packet::Welcome(3),
            Packet::Refused(Refusal::OtherProtocol),
            Packet::Refused(Refusal::Full),
            Packet::Goodbye,
            Packet::Token,
            Packet::Restart,
            Packet::Data(Data::default()),
            Packet::Data(Data {
                number: 300,
                answer: Some(answer),
                messages: vec![message(0), message(5000)],
            }),
        ]
    }

    #[test]
    fn packets_come_back_the_same() {
        for packet in packets() {
            assert_eq!(Packet::read(&packet.write(TOKEN)), Ok((TOKEN, packet)));
        }
    }

    #[test]
    fn a_cut_packet_is_refused_or_shorter() {
        for packet in packets() {
            let bytes = packet.write(TOKEN);
            for size in 0..bytes.len() {
                assert_ne!(Packet::read(&bytes[..size]), Ok((TOKEN, packet.clone())));
            }
        }
        assert!(Packet::read(b"GET / HTTP/1.1").is_err());
    }
}
