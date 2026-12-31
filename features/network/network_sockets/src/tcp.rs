use crate::search::{Found, Search, resolve};
use crate::{problem, text};
use network_types::{Endpoint, NetworkError, Peer, Transport, TransportEvent};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// Every packet arrives in order, but one that is lost delays all those that follow.
pub struct Tcp;

const LARGEST_PACKET: usize = 1 << 16;
/// The size of each packet comes before it.
const HEADER: usize = 4;
/// Someone who reads slower than that is gone.
const MOST_WAITING: usize = 1 << 22;
/// How much to read at once from each one.
const MOST_READ: usize = 1 << 20;
const MOST_PEERS: usize = 1024;
const CONNECTION_TIME: Duration = Duration::from_secs(5);
/// How long an address has to answer at first, when the name of the server means several ones.
const ANSWER_TIME: Duration = Duration::from_secs(1);

impl Transport for Tcp {
    fn id(&self) -> &'static str {
        "tcp"
    }

    fn is_stream(&self) -> bool {
        true
    }

    fn largest_packet(&self) -> usize {
        LARGEST_PACKET
    }

    fn listen(&self, address: &str) -> Result<Box<dyn Endpoint>, NetworkError> {
        let open = || {
            let listener = TcpListener::bind(address)?;
            listener.set_nonblocking(true)?;
            Ok(listener)
        };
        let listener = open().map_err(|error| problem(address, &error))?;
        Ok(Box::new(TcpServer {
            listener,
            links: BTreeMap::new(),
            next: Peer::SERVER.0,
        }))
    }

    /// The system only gives control back once the server answered, so the search is on
    /// another thread.
    fn connect(&self, address: &str) -> Result<Box<dyn Endpoint>, NetworkError> {
        let open = |address: &str| {
            let addresses = resolve(address)?;
            open(&addresses, |it, time| {
                TcpStream::connect_timeout(it, time).ok()
            })
        };
        Ok(Box::new(TcpClient {
            opening: Search::new(address, open),
            link: None,
            early: Vec::new(),
        }))
    }
}

/// Opens a link with the first address that answers. `None` if there is none. When there are
/// several, each one first gets a short time, for one that never answers to not hide the others.
///
/// # Arguments
///
/// * `addresses` - Those that the name of the server may mean.
/// * `connect` - Opens a link with an address, which has this time to answer.
fn open<T>(
    addresses: &[SocketAddr],
    mut connect: impl FnMut(&SocketAddr, Duration) -> Option<T>,
) -> Option<T> {
    let hurried = match addresses.len() {
        0 | 1 => &[],
        _ => addresses,
    };
    let hurried = hurried.iter().map(|it| (it, ANSWER_TIME));
    let patient = addresses.iter().map(|it| (it, CONNECTION_TIME));
    let mut tries = hurried.chain(patient);
    tries.find_map(|(address, time)| connect(address, time))
}

struct TcpServer {
    listener: TcpListener,
    links: BTreeMap<Peer, Link>,
    next: u64,
}

struct TcpClient {
    opening: Search<TcpStream>,
    link: Option<Link>,
    /// Packets that wait for the link.
    early: Vec<Vec<u8>>,
}

struct Link {
    stream: TcpStream,
    since: Instant,
    /// Whether a packet came.
    has_spoken: bool,
    received: Vec<u8>,
    waiting: Vec<u8>,
    is_closed: bool,
}

impl Link {
    /// A link that was just opened. Small packets do not wait to be sent with others.
    ///
    /// # Arguments
    ///
    /// * `stream` - The stream.
    fn new(stream: TcpStream) -> std::io::Result<Self> {
        stream.set_nonblocking(true)?;
        stream.set_nodelay(true)?;
        Ok(Self {
            stream,
            since: Instant::now(),
            has_spoken: false,
            received: Vec::new(),
            waiting: Vec::new(),
            is_closed: false,
        })
    }

    /// Adds a packet to what goes to the other end. The link closes if too much is
    /// waiting.
    ///
    /// # Arguments
    ///
    /// * `packet` - The packet.
    fn send(&mut self, packet: &[u8]) {
        self.waiting.extend((packet.len() as u32).to_le_bytes());
        self.waiting.extend(packet);
        self.is_closed |= self.waiting.len() > MOST_WAITING;
        self.flush();
    }

    fn flush(&mut self) {
        while !self.waiting.is_empty() && !self.is_closed {
            match self.stream.write(&self.waiting) {
                Ok(0) => self.is_closed = true,
                Ok(size) => drop(self.waiting.drain(..size)),
                Err(error) if error.kind() == ErrorKind::WouldBlock => return,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => self.is_closed = true,
            }
        }
    }

    /// Whole packets that arrived.
    fn receive(&mut self) -> Vec<Vec<u8>> {
        self.flush();
        let mut buffer = [0; 1 << 14];
        let mut read = 0;
        while read < MOST_READ && !self.is_closed {
            match self.stream.read(&mut buffer) {
                Ok(0) => self.is_closed = true,
                Ok(size) => {
                    self.received.extend(&buffer[..size]);
                    read += size;
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => self.is_closed = true,
            }
        }
        self.split()
    }

    /// A packet that is too large does not come from this engine, and closes the link.
    fn split(&mut self) -> Vec<Vec<u8>> {
        let mut packets = Vec::new();
        let mut start = 0;
        while let Some(header) = self.received[start..].first_chunk::<HEADER>() {
            let size = u32::from_le_bytes(*header) as usize;
            if size > LARGEST_PACKET {
                self.is_closed = true;
                break;
            }
            let begin = start + HEADER;
            let Some(packet) = self.received.get(begin..begin + size) else {
                break;
            };
            packets.push(packet.to_vec());
            start = begin + size;
        }
        self.received.drain(..start);
        packets
    }

    /// Adds what arrived. Returns whether it is still open. One that never speaks is
    /// closed, because it takes the place of someone else.
    ///
    /// # Arguments
    ///
    /// * `peer` - Who is at the other end.
    /// * `events` - Where to add what arrived.
    fn read_events(&mut self, peer: Peer, events: &mut Vec<TransportEvent>) -> bool {
        let packets = self.receive().into_iter();
        self.has_spoken |= packets.len() > 0;
        self.is_closed |= !self.has_spoken && self.since.elapsed() > CONNECTION_TIME;
        events.extend(packets.map(|packet| TransportEvent::Packet(peer, packet)));
        if self.is_closed {
            events.push(TransportEvent::Closed(peer));
        }
        !self.is_closed
    }
}

impl TcpServer {
    fn accept(&mut self) {
        while let Ok((stream, _)) = self.listener.accept() {
            if self.links.len() < MOST_PEERS
                && let Ok(link) = Link::new(stream)
            {
                self.links.insert(Peer(self.next), link);
                self.next += 1;
            }
        }
    }
}

impl Endpoint for TcpServer {
    fn address(&self) -> String {
        text(self.listener.local_addr())
    }

    fn send(&mut self, peer: Peer, packet: &[u8]) -> Result<(), NetworkError> {
        if let Some(link) = self.links.get_mut(&peer) {
            link.send(packet);
        }
        Ok(())
    }

    fn receive(&mut self) -> Vec<TransportEvent> {
        self.accept();
        let mut events = Vec::new();
        self.links
            .retain(|peer, link| link.read_events(*peer, &mut events));
        events
    }

    fn close(&mut self, peer: Peer) {
        self.links.remove(&peer);
    }
}

impl TcpClient {
    /// Returns whether the server refused.
    fn finish_opening(&mut self) -> bool {
        self.link = match self.opening.poll() {
            Found::NotYet => return false,
            Found::Nothing => return self.link.is_none(),
            Found::This(stream) => Link::new(stream).ok(),
        };
        if let Some(link) = &mut self.link {
            for packet in self.early.drain(..) {
                link.send(&packet);
            }
        }
        self.link.is_none()
    }
}

impl Endpoint for TcpClient {
    fn address(&self) -> String {
        let link = self.link.as_ref();
        link.map_or_else(String::new, |link| text(link.stream.local_addr()))
    }

    fn send(&mut self, _: Peer, packet: &[u8]) -> Result<(), NetworkError> {
        match &mut self.link {
            Some(link) => link.send(packet),
            None => self.early.push(packet.to_vec()),
        }
        Ok(())
    }

    fn receive(&mut self) -> Vec<TransportEvent> {
        let mut events = Vec::new();
        if self.finish_opening() {
            events.push(TransportEvent::Closed(Peer::SERVER));
        }
        let link = self.link.as_mut();
        if link.is_some_and(|link| !link.read_events(Peer::SERVER, &mut events)) {
            self.link = None;
        }
        events
    }

    fn close(&mut self, _: Peer) {
        self.link = None;
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::thread;

    /// Waits for something to arrive.
    ///
    /// # Arguments
    ///
    /// * `endpoint` - Where it arrives.
    pub fn receive(endpoint: &mut dyn Endpoint) -> Vec<TransportEvent> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            let events = endpoint.receive();
            if !events.is_empty() {
                return events;
            }
            thread::sleep(Duration::from_millis(1));
        }
        panic!("nothing came");
    }

    /// A client finds its server in the background.
    ///
    /// # Arguments
    ///
    /// * `client` - The endpoint of the client.
    pub fn wait_until_open(client: &mut dyn Endpoint) {
        let start = Instant::now();
        while client.address().is_empty() {
            assert!(start.elapsed() < Duration::from_secs(5));
            assert_eq!(client.receive(), []);
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// Two clients send a packet to a server, which answers them. They connect one
    /// after the other, for the server to know them in this order.
    ///
    /// # Arguments
    ///
    /// * `transport` - The transport to test.
    pub fn exchange(transport: &dyn Transport) {
        let mut server = transport.listen("127.0.0.1:0").unwrap();
        let mut clients = Vec::new();
        for index in 0..2 {
            clients.push(transport.connect(&server.address()).unwrap());
            let client = &mut clients[index];
            let packet = vec![index as u8; transport.largest_packet()];
            wait_until_open(&mut **client);
            client.send(Peer::SERVER, &packet).unwrap();
            let start = Instant::now();
            let mut events = Vec::new();
            while events.is_empty() && start.elapsed() < Duration::from_secs(5) {
                _ = client.receive();
                events = server.receive();
            }
            let peer = Peer(index as u64);
            assert_eq!(events, [TransportEvent::Packet(peer, packet)]);
            server.send(peer, &[index as u8, 7]).unwrap();
            let expected = TransportEvent::Packet(Peer::SERVER, vec![index as u8, 7]);
            assert_eq!(receive(&mut **client), [expected]);
        }
    }

    #[test]
    fn packets_go_both_ways() {
        exchange(&Tcp);
    }

    /// It leaves once there is a link.
    #[test]
    fn a_client_that_leaves_is_noticed() {
        let mut server = Tcp.listen("127.0.0.1:0").unwrap();
        let mut client = Tcp.connect(&server.address()).unwrap();
        client.send(Peer::SERVER, b"hello").unwrap();
        wait_until_open(&mut *client);
        assert_eq!(receive(&mut *server).len(), 1);
        drop(client);
        assert_eq!(receive(&mut *server), [TransportEvent::Closed(Peer(0))]);
    }

    #[test]
    fn nobody_at_the_address_is_noticed() {
        let server = Tcp.listen("127.0.0.1:0").unwrap();
        let address = server.address();
        drop(server);
        let mut client = Tcp.connect(&address).unwrap();
        assert_eq!(receive(&mut *client), [TransportEvent::Closed(Peer(0))]);
    }

    #[test]
    fn nonsense_closes_the_link() {
        let mut server = Tcp.listen("127.0.0.1:0").unwrap();
        let mut stream = TcpStream::connect(server.address()).unwrap();
        stream.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        assert_eq!(receive(&mut *server), [TransportEvent::Closed(Peer(0))]);
    }

    /// Tries to open a link with servers that take some time to answer. Gives the place of the
    /// one that did, and the time that it took.
    ///
    /// # Arguments
    ///
    /// * `delays` - How long each one takes.
    fn open_with_delays(delays: &[Duration]) -> (Option<usize>, Duration) {
        let addresses = (0..delays.len()).map(|port| ([127, 0, 0, 1], port as u16).into());
        let addresses: Vec<SocketAddr> = addresses.collect();
        let mut spent = Duration::ZERO;
        let opened = open(&addresses, |address, time| {
            let index = usize::from(address.port());
            spent += time.min(delays[index]);
            (delays[index] <= time).then_some(index)
        });
        (opened, spent)
    }

    /// The game gives up after the time of a connection.
    #[test]
    fn an_address_that_never_answers_leaves_time_for_the_next_one() {
        let quick = Duration::from_millis(10);
        let (opened, spent) = open_with_delays(&[Duration::MAX, quick]);
        assert_eq!(opened, Some(1));
        assert!(spent < CONNECTION_TIME / 2, "{spent:?}");
    }

    #[test]
    fn a_server_that_is_slow_is_still_found() {
        let slow = Duration::from_secs(2);
        assert_eq!(open_with_delays(&[slow]), (Some(0), slow));
        assert_eq!(open_with_delays(&[slow, Duration::ZERO]).0, Some(1));
        assert_eq!(open_with_delays(&[slow, slow]).0, Some(0));
        assert_eq!(open_with_delays(&[Duration::MAX]), (None, CONNECTION_TIME));
    }
}
