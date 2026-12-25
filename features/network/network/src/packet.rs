//! What games say to each other apart from the messages of the protocol.

use network_types::{BitReader, BitWriter, NetworkError};

/// Starts the first packet, to leave out what comes from another program. It changes with the
/// format of packets.
const SIGNATURE: u64 = 0x6e65_7401;

#[derive(Clone, Debug, PartialEq)]
pub enum Packet {
    /// A client wants to play, with the protocol that has this digest.
    Hello(u64),
    /// It is accepted, as this player.
    Welcome(u32),
    Refused(Refusal),
    /// See [`Connection`](crate::connection::Connection).
    Data(Data),
    Goodbye,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    OtherProtocol,
    Full,
}

impl Refusal {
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
    /// One bit for each of the 32 that come before.
    pub before: u32,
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
    pub fn write(&self) -> Vec<u8> {
        let mut writer = BitWriter::default();
        match self {
            Self::Hello(digest) => {
                writer.write(0, 8);
                writer.write(SIGNATURE, 32);
                writer.write(*digest, 64);
            }
            Self::Welcome(player) => {
                writer.write(1, 8);
                writer.write_small(u64::from(*player));
            }
            Self::Refused(refusal) => {
                writer.write(2, 8);
                writer.write(u64::from(*refusal == Refusal::Full), 8);
            }
            Self::Data(data) => {
                writer.write(3, 8);
                data.write(&mut writer);
            }
            Self::Goodbye => writer.write(4, 8),
        }
        writer.finish()
    }

    /// The bytes can come from anyone.
    pub fn read(bytes: &[u8]) -> Result<Self, NetworkError> {
        let wrong = || NetworkError::new("a packet makes no sense");
        let mut reader = BitReader::new(bytes);
        let packet = match reader.read(8)? {
            0 if reader.read(32)? == SIGNATURE => Self::Hello(reader.read(64)?),
            1 => Self::Welcome(small(&mut reader)?),
            2 => Self::Refused(match reader.read(8)? {
                0 => Refusal::OtherProtocol,
                _ => Refusal::Full,
            }),
            3 => Self::Data(Data::read(&mut reader)?),
            4 => Self::Goodbye,
            _ => return Err(wrong()),
        };
        match reader.remaining() {
            0 => Ok(packet),
            _ => Err(wrong()),
        }
    }
}

impl Data {
    fn write(&self, writer: &mut BitWriter) {
        writer.write_small(u64::from(self.number));
        writer.write(u64::from(self.answer.is_some()), 8);
        if let Some(answer) = self.answer {
            writer.write_small(u64::from(answer.last));
            writer.write(u64::from(answer.before), 32);
            writer.write_small(u64::from(answer.held));
        }
        for message in &self.messages {
            writer.write_small(message.message as u64);
            writer.write_small(u64::from(message.number));
            writer.write_bytes(&message.body);
        }
    }

    fn read(reader: &mut BitReader) -> Result<Self, NetworkError> {
        let number = small(reader)?;
        let answer = match reader.read(8)? {
            0 => None,
            _ => Some(Answer {
                last: small(reader)?,
                before: reader.read(32)? as u32,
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

fn small(reader: &mut BitReader) -> Result<u32, NetworkError> {
    let number = reader.read_small()?.try_into();
    number.map_err(|_| NetworkError::new("a number is too large"))
}

#[cfg(test)]
mod tests {
    use super::*;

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
            Packet::Hello(u64::MAX - 1),
            Packet::Welcome(3),
            Packet::Refused(Refusal::OtherProtocol),
            Packet::Refused(Refusal::Full),
            Packet::Goodbye,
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
            assert_eq!(Packet::read(&packet.write()), Ok(packet));
        }
    }

    #[test]
    fn a_cut_packet_is_refused_or_shorter() {
        for packet in packets() {
            let bytes = packet.write();
            for size in 0..bytes.len() {
                assert_ne!(Packet::read(&bytes[..size]), Ok(packet.clone()));
            }
        }
        assert!(Packet::read(b"GET / HTTP/1.1").is_err());
    }
}
