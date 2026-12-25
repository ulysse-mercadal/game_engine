//! Who joins a session, and who leaves it.

use super::meter::Meter;
use super::{Other, Session, Stranger};
use crate::connection::{Connection, TIMEOUT};
use crate::packet::{Hello, Packet, Refusal};
use network_types::{Moment, NetworkError, Peer, Side};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::time::Duration;

/// How often a client asks to join, until it is answered.
const ASK_PERIOD: Duration = Duration::from_millis(250);
const MOST_PLAYERS: usize = 64;

impl Session {
    pub(super) fn players(&self) -> Vec<u32> {
        let players = self.others.values().filter_map(|other| other.player);
        let mut players: Vec<_> = players.collect();
        players.sort_unstable();
        players
    }

    /// Asks the server to join.
    pub(super) fn ask(&mut self) -> Result<(), NetworkError> {
        if self.time.saturating_sub(self.joining_since) > TIMEOUT {
            let refusal = self.refusal.map(Refusal::text);
            let reason = refusal.unwrap_or("the server does not answer");
            return Err(NetworkError::new(reason));
        }
        let is_late = |asked| self.time.saturating_sub(asked) >= ASK_PERIOD;
        if self.asked.is_none_or(is_late) {
            self.say_hello();
        }
        Ok(())
    }

    pub(super) fn say_hello(&mut self) {
        self.asked = Some(self.time);
        let hello = Hello {
            digest: self.codec.protocol.digest(),
            wanted: self.wanted,
        };
        self.send(Peer::SERVER, &Packet::Hello(hello));
    }

    /// Remembers someone who takes part in the game.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `player` - Their number, for the server.
    /// * `token` - The token of the link.
    pub(super) fn add(&mut self, peer: Peer, player: Option<u32>, token: u64) {
        let protocol = &self.codec.protocol;
        let connection = Connection::new(protocol, self.is_stream, self.largest_packet, self.time);
        self.others.insert(
            peer,
            Other {
                player,
                token,
                messages: (self.time, 0),
                connection,
                sent: Meter::default(),
                received: Meter::default(),
            },
        );
    }

    /// Someone wants to play. Nothing happens in the game until it proved where it is.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `token` - The token that came with the packet.
    /// * `hello` - What they ask for.
    pub(super) fn answer_hello(&mut self, peer: Peer, token: u64, hello: Hello) {
        let is_known = self.others.contains_key(&peer);
        let stranger = self.strangers.entry(peer).or_insert_with(|| Stranger {
            since: self.time,
            token: random_token(),
        });
        match is_known || stranger.token == token {
            true => self.welcome(peer, hello),
            false => self.send(peer, &Packet::Token),
        }
        if self.others.contains_key(&peer) {
            self.strangers.remove(&peer);
        }
    }

    /// Lets someone in, or tells them why not. Someone who is already in is told again,
    /// because the first answer may have been lost. A refusal does not close the link
    /// at once, for it to arrive.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `hello` - What they ask for.
    fn welcome(&mut self, peer: Peer, hello: Hello) {
        if let Some(other) = self.others.get_mut(&peer) {
            other.connection.hear(self.time);
            if let Some(player) = other.player {
                self.send(peer, &Packet::Welcome(player));
            }
            return;
        }
        let refusal = if hello.digest != self.codec.protocol.digest() {
            Some(Refusal::OtherProtocol)
        } else if self.others.len() >= MOST_PLAYERS {
            Some(Refusal::Full)
        } else {
            None
        };
        if let Some(refusal) = refusal {
            return self.send(peer, &Packet::Refused(refusal));
        }
        let player = self.free_player(hello.wanted);
        let token = self.strangers.get(&peer).map_or(0, |it| it.token);
        self.add(peer, Some(player), token);
        self.send(peer, &Packet::Welcome(player));
        self.update_players();
        self.run_script(Moment::Join, None, &[player.into()]);
    }

    /// The number of a new player: the one that it wants if it is from 1 to 64 and
    /// nobody has it, or else the first free one.
    ///
    /// # Arguments
    ///
    /// * `wanted` - The number, or 0 if any is fine.
    fn free_player(&self, wanted: u32) -> u32 {
        let players = self.players();
        let is_free = |number: &u32| !players.contains(number);
        let is_possible = (1..=MOST_PLAYERS as u32).contains(&wanted);
        let wanted = Some(wanted).filter(|it| is_possible && is_free(it));
        wanted.or_else(|| (1..).find(is_free)).unwrap_or(1)
    }

    fn update_players(&self) {
        let players = self.players();
        self.script.host(|host| host.players = players);
    }

    /// Someone is gone. For a client it is the server, and the game is over, unless a
    /// new script makes the server start again: it may not listen yet, or could not
    /// tell it.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `reason` - Why, for the player.
    pub(super) fn lose(&mut self, peer: Peer, reason: &str) -> Result<(), NetworkError> {
        let other = self.others.remove(&peer);
        self.strangers.remove(&peer);
        self.link.close(peer);
        if self.side == Side::Client {
            let is_rejoining = self.is_rejoining && self.player.is_none();
            if is_rejoining || self.has_other_protocol {
                self.restart = Some(self.time + ASK_PERIOD);
                return Ok(());
            }
            return Err(NetworkError::new(match self.player {
                Some(_) => reason,
                None => "nobody answers at this address",
            }));
        }
        self.update_players();
        if let Some(player) = other.and_then(|other| other.player) {
            self.run_script(Moment::Leave, None, &[player.into()]);
        }
        Ok(())
    }

    /// Someone who does not join takes the place of others.
    pub(super) fn forget_strangers(&mut self) {
        let now = self.time;
        let (link, strangers) = (&mut self.link, &mut self.strangers);
        strangers.retain(|peer, stranger| {
            let is_kept = now.saturating_sub(stranger.since) <= TIMEOUT;
            if !is_kept {
                link.close(*peer);
            }
            is_kept
        });
    }
}

/// Nobody can guess it.
///
/// The standard library asks the system for random keys.
fn random_token() -> u64 {
    let hasher = RandomState::new().build_hasher();
    hasher.finish().max(1)
}
