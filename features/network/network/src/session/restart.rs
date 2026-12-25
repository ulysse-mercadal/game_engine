//! Goes on with another version of the script, in the same session or in the next one.

use super::door::{Door, find_transport};
use super::{Opening, Session};
use crate::codec::Codec;
use crate::packet::Packet;
use crate::script::Script;
use engine_api::{Extensions, Launch};
use network_types::{NetworkError, Side};
use std::sync::Arc;
use std::time::Duration;

/// How long a server tells its clients that it starts again, before it does.
const RESTART_TIME: Duration = Duration::from_millis(100);

impl Session {
    /// Goes on with another version of the script. One that is wrong changes nothing.
    /// If the messages or the transport are not the same, the session has to start
    /// again, because messages on their way have another meaning.
    ///
    /// # Arguments
    ///
    /// * `text` - What is in the script.
    /// * `extensions` - Where the plugins are.
    pub fn reload(&mut self, text: String, extensions: &Extensions) {
        let loaded = Script::load(&self.watch.path, &text, extensions);
        let loaded = loaded.and_then(|(script, protocol)| {
            let codec = Codec::new(protocol, extensions)?;
            Ok((script, codec))
        });
        let (script, codec) = match loaded {
            Ok(loaded) => loaded,
            Err(error) => return self.complain(error),
        };
        let (new, old) = (&codec.protocol, &self.codec.protocol);
        self.has_other_protocol = new.transport != old.transport || new.digest() != old.digest();
        if self.has_other_protocol {
            if let Err(error) = self.prepare_restart(&new.transport, extensions) {
                self.complain(error);
            }
            return;
        }
        self.script = script;
        self.codec = Arc::new(codec);
        self.has_started = false;
    }

    /// Tells when the next session starts. Fails if it could not start, while this one
    /// can still go on.
    ///
    /// A server that keeps its transport also keeps its address open, see
    /// [`Self::next_opening`]. A client that plays waits for the server to tell when, if it
    /// takes the new script too.
    ///
    /// # Arguments
    ///
    /// * `transport` - Name of the transport.
    /// * `extensions` - Where the plugins are.
    fn prepare_restart(
        &mut self,
        transport: &str,
        extensions: &Extensions,
    ) -> Result<(), NetworkError> {
        find_transport(transport, extensions)?;
        match self.side {
            Side::Server => {
                self.next_door = match transport == self.codec.protocol.transport {
                    true => None,
                    false => {
                        let launch = Launch::Host(self.link.address());
                        Some(Door::open(&launch, transport, extensions)?)
                    }
                };
                self.restart = Some(self.time + RESTART_TIME);
            }
            Side::Client if self.player.is_some() => {}
            Side::Client => self.restart = Some(self.time),
        }
        Ok(())
    }

    /// How to start the session that takes the place of this one, once it is time.
    ///
    /// The server keeps the port that the system may have chosen, and everyone stays
    /// who they were. Its address stays open, so that no other program can take it meanwhile.
    /// This session can only be dropped after that.
    pub fn next_opening(&mut self) -> Option<Opening> {
        if self.restart.is_none_or(|time| time > self.time) {
            return None;
        }
        let (launch, doors) = match self.side {
            Side::Server => (Launch::Host(self.link.address()), self.take_doors()),
            Side::Client => (self.launch.clone(), Vec::new()),
        };
        Some(Opening {
            launch,
            time: self.time,
            joining_since: Some(match self.is_rejoining && self.player.is_none() {
                true => self.joining_since,
                false => self.time,
            }),
            doors,
            wanted: self.player.unwrap_or(self.wanted),
        })
    }

    /// What is open, once everyone who uses it is gone: the transport of this session, and the
    /// one that was asked for since then.
    fn take_doors(&mut self) -> Vec<Door> {
        self.say_goodbye();
        let endpoint = self.link.take_endpoint();
        let current = endpoint.map(|endpoint| Door {
            transport: self.codec.protocol.transport.clone(),
            endpoint,
            is_stream: self.is_stream,
            largest_packet: self.largest_packet,
        });
        current.into_iter().chain(self.next_door.take()).collect()
    }

    /// Tells the others that this session is over, so that they do not wait for nothing.
    pub(super) fn say_goodbye(&mut self) {
        for (peer, other) in &self.others {
            let goodbye = Packet::Goodbye.write(other.token);
            self.link.send_now(*peer, &goodbye);
        }
    }

    /// The clients leave, and come back with the new script.
    pub(super) fn announce_restart(&mut self) {
        if self.side == Side::Server {
            for (peer, other) in &self.others {
                let packet = Packet::Restart.write(other.token);
                self.link.send_now(*peer, &packet);
            }
        }
    }
}
