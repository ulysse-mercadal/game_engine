use crate::search::{Found, Search, resolve};
use crate::{problem, text};
use network_types::{Endpoint, NetworkError, Peer, Transport, TransportEvent};
use std::collections::{BTreeMap, VecDeque};
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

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
/// How long an address has to answer, when the name of the server means several ones.
const ANSWER_TIME: Duration = Duration::from_secs(1);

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
        let open = || {
            let socket = UdpSocket::bind(address)?;
            socket.set_nonblocking(true)?;
            Ok(socket)
        };
        Ok(Box::new(UdpServer {
            socket: open().map_err(|error| problem(address, &error))?,
            addresses: BTreeMap::new(),
            peers: BTreeMap::new(),
            next: Peer::SERVER.0,
        }))
    }

    fn connect(&self, address: &str) -> Result<Box<dyn Endpoint>, NetworkError> {
        Ok(Box::new(UdpClient::new(Search::new(address, resolve))))
    }
}

/// Only knows its server.
struct UdpClient {
    search: Search<Vec<SocketAddr>>,
    /// Those that the name of the server may mean, the next one to try first.
    addresses: VecDeque<SocketAddr>,
    socket: Option<UdpSocket>,
    /// When this address was chosen.
    since: Instant,
    /// The server answered, so its address is the right one.
    has_heard: bool,
}

impl UdpClient {
    /// A client that does not know its server yet.
    ///
    /// # Arguments
    ///
    /// * `search` - Finds the addresses of the server.
    fn new(search: Search<Vec<SocketAddr>>) -> Self {
        Self {
            search,
            addresses: VecDeque::new(),
            socket: None,
            since: Instant::now(),
            has_heard: false,
        }
    }

    /// Returns whether there is nothing at the address.
    fn find_server(&mut self) -> bool {
        match self.search.poll() {
            Found::NotYet => false,
            Found::Nothing => self.socket.is_none(),
            Found::This(addresses) => {
                self.addresses = addresses.into();
                self.try_next();
                self.socket.is_none()
            }
        }
    }

    /// Goes to the next address, and to the first one after the last.
    fn try_next(&mut self) {
        self.since = Instant::now();
        for _ in 0..self.addresses.len() {
            self.addresses.rotate_left(1);
            let server = self.addresses.back();
            if let Some(Ok(socket)) = server.map(|server| connect(*server)) {
                self.socket = Some(socket);
                return;
            }
        }
    }
}

/// Opens a socket that only hears a server. What comes from others is ignored.
///
/// # Arguments
///
/// * `server` - Address of the server.
fn connect(server: SocketAddr) -> std::io::Result<UdpSocket> {
    let any: SocketAddr = match server {
        SocketAddr::V4(_) => ([0; 4], 0).into(),
        SocketAddr::V6(_) => ([0_u16; 8], 0).into(),
    };
    let socket = UdpSocket::bind(any)?;
    socket.set_nonblocking(true)?;
    socket.connect(server)?;
    Ok(socket)
}

impl Endpoint for UdpClient {
    fn address(&self) -> String {
        let socket = self.socket.as_ref();
        socket.map_or_else(String::new, |socket| text(socket.local_addr()))
    }

    /// What cannot go is lost, as what goes on the network can be.
    fn send(&mut self, _: Peer, packet: &[u8]) -> Result<(), NetworkError> {
        if let Some(socket) = &self.socket {
            _ = socket.send(packet);
        }
        Ok(())
    }

    fn receive(&mut self) -> Vec<TransportEvent> {
        if self.find_server() {
            return vec![TransportEvent::Closed(Peer::SERVER)];
        }
        let Some(socket) = &self.socket else {
            return Vec::new();
        };
        let mut packets = Vec::new();
        let is_refused = read(socket, |_, packet| packets.push(packet));
        self.has_heard |= !packets.is_empty();
        let is_wrong = is_refused || self.since.elapsed() > ANSWER_TIME;
        if is_wrong && !self.has_heard && self.addresses.len() > 1 {
            self.try_next();
        }
        let packets = packets.into_iter();
        packets
            .map(|packet| TransportEvent::Packet(Peer::SERVER, packet))
            .collect()
    }

    fn close(&mut self, _: Peer) {
        self.socket = None;
    }
}

/// Gives every packet that waits. Returns whether one that was sent found nobody, which
/// Windows calls a reset.
///
/// # Arguments
///
/// * `socket` - The socket.
/// * `give` - Takes each packet, with the address that it comes from.
fn read(socket: &UdpSocket, mut give: impl FnMut(SocketAddr, Vec<u8>)) -> bool {
    let mut buffer = vec![0; BUFFER];
    let mut is_refused = false;
    for _ in 0..MOST_AT_ONCE {
        match socket.recv_from(&mut buffer) {
            Ok((size, address)) => give(address, buffer[..size].to_vec()),
            Err(error) if error.kind() == ErrorKind::WouldBlock => break,
            Err(error) => {
                let refusals = [ErrorKind::ConnectionRefused, ErrorKind::ConnectionReset];
                is_refused |= refusals.contains(&error.kind());
            }
        }
    }
    is_refused
}

struct UdpServer {
    socket: UdpSocket,
    addresses: BTreeMap<Peer, SocketAddr>,
    peers: BTreeMap<SocketAddr, Peer>,
    next: u64,
}

impl UdpServer {
    /// The one at an address, which may be new. `None` if there are too many.
    ///
    /// # Arguments
    ///
    /// * `address` - The address.
    fn peer(&mut self, address: SocketAddr) -> Option<Peer> {
        if let Some(peer) = self.peers.get(&address) {
            return Some(*peer);
        }
        if self.peers.len() >= MOST_PEERS {
            return None;
        }
        let peer = Peer(self.next);
        self.next += 1;
        self.addresses.insert(peer, address);
        self.peers.insert(address, peer);
        Some(peer)
    }
}

impl Endpoint for UdpServer {
    fn address(&self) -> String {
        text(self.socket.local_addr())
    }

    /// What cannot go is lost, as what goes on the network can be.
    fn send(&mut self, peer: Peer, packet: &[u8]) -> Result<(), NetworkError> {
        if let Some(address) = self.addresses.get(&peer) {
            _ = self.socket.send_to(packet, address);
        }
        Ok(())
    }

    fn receive(&mut self) -> Vec<TransportEvent> {
        let mut packets = Vec::new();
        read(&self.socket, |address, packet| {
            packets.push((address, packet));
        });
        let packets = packets.into_iter().filter_map(|(address, packet)| {
            let peer = self.peer(address)?;
            Some(TransportEvent::Packet(peer, packet))
        });
        packets.collect()
    }

    fn close(&mut self, peer: Peer) {
        if let Some(address) = self.addresses.remove(&peer) {
            self.peers.remove(&address);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tcp::tests::{exchange, receive, wait_until_open};

    #[test]
    fn packets_go_both_ways() {
        exchange(&Udp);
    }

    /// `localhost` can also mean another address, where nobody listens.
    #[test]
    fn a_server_is_found_by_its_name() {
        let mut server = Udp.listen("127.0.0.1:0").unwrap();
        let port = server.address().rsplit_once(':').unwrap().1.to_owned();
        let mut client = Udp.connect(&format!("localhost:{port}")).unwrap();
        let start = Instant::now();
        while server.receive().is_empty() {
            assert!(start.elapsed() < Duration::from_secs(5));
            client.send(Peer::SERVER, b"hello").unwrap();
            assert_eq!(client.receive(), []);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// The client stays with the address that answers.
    #[test]
    fn an_address_that_never_answers_is_left() {
        let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut server = Udp.listen("127.0.0.1:0").unwrap();
        let addresses = format!("{} {}", text(silent.local_addr()), server.address());
        let read = |text: &str| text.split(' ').map(|it| it.parse().ok()).collect();
        let mut client = UdpClient::new(Search::new(&addresses, read));
        let start = Instant::now();
        while server.receive().is_empty() {
            assert!(start.elapsed() < Duration::from_secs(5));
            client.send(Peer::SERVER, b"hello").unwrap();
            assert_eq!(client.receive(), []);
            std::thread::sleep(Duration::from_millis(1));
        }
        server.send(Peer(0), b"welcome").unwrap();
        assert_eq!(receive(&mut client).len(), 1);
        let address = client.address();
        client.since = start;
        assert_eq!(client.receive(), []);
        assert_eq!(client.address(), address);
    }

    #[test]
    fn a_client_only_listens_to_its_server() {
        let mut server = Udp.listen("127.0.0.1:0").unwrap();
        let mut client = Udp.connect(&server.address()).unwrap();
        wait_until_open(&mut *client);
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
