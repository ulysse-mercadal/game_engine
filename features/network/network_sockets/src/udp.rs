use crate::{problem, resolve};
use network_types::{Endpoint, NetworkError, Peer, Transport, TransportEvent};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};

/// Packets that may be lost, late, or arrive twice.
pub struct Udp;

/// What goes everywhere in one piece. A larger one would be cut, and lost with any part.
const LARGEST_PACKET: usize = 1200;
/// Room for the largest one that can exist.
const BUFFER: usize = 1 << 16;
/// Someone could send faster than they are read.
const MOST_AT_ONCE: usize = 4096;
/// A machine can pretend to be many others.
const MOST_PEERS: usize = 1024;

impl Transport for Udp {
    fn id(&self) -> &'static str {
        "udp"
    }

    fn is_stream(&self) -> bool {
        false
    }

    fn largest_packet(&self) -> usize {
        LARGEST_PACKET
    }

    fn listen(&self, address: &str) -> Result<Box<dyn Endpoint>, NetworkError> {
        Ok(Box::new(UdpEndpoint::open(address, resolve(address)?)?))
    }

    fn connect(&self, address: &str) -> Result<Box<dyn Endpoint>, NetworkError> {
        let server = resolve(address)?;
        let any: SocketAddr = match server {
            SocketAddr::V4(_) => ([0; 4], 0).into(),
            SocketAddr::V6(_) => ([0_u16; 8], 0).into(),
        };
        let mut endpoint = UdpEndpoint::open(address, any)?;
        // The others are ignored.
        let connected = endpoint.socket.connect(server);
        connected.map_err(|error| problem(address, &error))?;
        endpoint.is_client = true;
        endpoint.add(server);
        Ok(Box::new(endpoint))
    }
}

struct UdpEndpoint {
    socket: UdpSocket,
    addresses: BTreeMap<Peer, SocketAddr>,
    peers: BTreeMap<SocketAddr, Peer>,
    next: u64,
    is_client: bool,
}

impl UdpEndpoint {
    /// `asked` is what the user wrote.
    fn open(asked: &str, address: SocketAddr) -> Result<Self, NetworkError> {
        let open = || {
            let socket = UdpSocket::bind(address)?;
            socket.set_nonblocking(true)?;
            Ok(socket)
        };
        Ok(Self {
            socket: open().map_err(|error| problem(asked, &error))?,
            addresses: BTreeMap::new(),
            peers: BTreeMap::new(),
            next: Peer::SERVER.0,
            is_client: false,
        })
    }

    fn add(&mut self, address: SocketAddr) -> Peer {
        let peer = Peer(self.next);
        self.next += 1;
        self.addresses.insert(peer, address);
        self.peers.insert(address, peer);
        peer
    }

    /// `None` if there are too many.
    fn peer(&mut self, address: SocketAddr) -> Option<Peer> {
        if self.is_client {
            return Some(Peer::SERVER);
        }
        let known = self.peers.get(&address).copied();
        known.or_else(|| (self.peers.len() < MOST_PEERS).then(|| self.add(address)))
    }
}

impl Endpoint for UdpEndpoint {
    fn address(&self) -> String {
        let address = self.socket.local_addr();
        address.map_or_else(|_| String::new(), |it| it.to_string())
    }

    fn send(&mut self, peer: Peer, packet: &[u8]) -> Result<(), NetworkError> {
        let Some(address) = self.addresses.get(&peer) else {
            return Ok(());
        };
        let sent = match self.is_client {
            true => self.socket.send(packet),
            false => self.socket.send_to(packet, address),
        };
        match sent {
            Ok(_) => Ok(()),
            // As if the network had lost it. The other end may not be there yet.
            Err(error) if is_loss(error.kind()) => Ok(()),
            Err(error) => Err(problem(&address.to_string(), &error)),
        }
    }

    fn receive(&mut self) -> Vec<TransportEvent> {
        let mut events = Vec::new();
        let mut buffer = vec![0; BUFFER];
        for _ in 0..MOST_AT_ONCE {
            match self.socket.recv_from(&mut buffer) {
                Ok((size, address)) => {
                    if let Some(peer) = self.peer(address) {
                        events.push(TransportEvent::Packet(peer, buffer[..size].to_vec()));
                    }
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                // Tells that a packet sent before did not arrive.
                Err(_) => {}
            }
        }
        events
    }

    fn close(&mut self, peer: Peer) {
        if let Some(address) = self.addresses.remove(&peer) {
            self.peers.remove(&address);
        }
    }
}

fn is_loss(kind: ErrorKind) -> bool {
    use ErrorKind::{ConnectionRefused, ConnectionReset, Interrupted, WouldBlock};
    [ConnectionRefused, ConnectionReset, Interrupted, WouldBlock].contains(&kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tcp::tests::{exchange, receive};

    #[test]
    fn packets_go_both_ways() {
        exchange(&Udp);
    }

    #[test]
    fn a_client_only_listens_to_its_server() {
        let mut server = Udp.listen("127.0.0.1:0").unwrap();
        let mut client = Udp.connect(&server.address()).unwrap();
        client.send(Peer::SERVER, b"hello").unwrap();
        assert_eq!(receive(&mut *server).len(), 1);
        let port = client.address().rsplit_once(':').unwrap().1.to_owned();
        let other = UdpSocket::bind("127.0.0.1:0").unwrap();
        other.send_to(b"fake", format!("127.0.0.1:{port}")).unwrap();
        server.send(Peer(0), b"real").unwrap();
        let expected = TransportEvent::Packet(Peer::SERVER, b"real".to_vec());
        assert_eq!(receive(&mut *client), [expected]);
    }
}
