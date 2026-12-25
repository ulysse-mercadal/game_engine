use crate::{problem, resolve};
use network_types::{Endpoint, NetworkError, Peer, Transport, TransportEvent};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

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
        let wanted = resolve(address)?;
        let open = || {
            let listener = TcpListener::bind(wanted)?;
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

    fn connect(&self, address: &str) -> Result<Box<dyn Endpoint>, NetworkError> {
        let server = resolve(address)?;
        let (sender, opening) = channel();
        // The system only gives control back once the server answered.
        thread::spawn(move || {
            _ = sender.send(TcpStream::connect_timeout(&server, CONNECTION_TIME));
        });
        Ok(Box::new(TcpClient {
            opening: Mutex::new(Some(opening)),
            link: None,
            early: Vec::new(),
        }))
    }
}

struct TcpServer {
    listener: TcpListener,
    links: BTreeMap<Peer, Link>,
    next: u64,
}

struct TcpClient {
    /// `None` once it is open or refused.
    opening: Mutex<Option<Receiver<std::io::Result<TcpStream>>>>,
    link: Option<Link>,
    /// Packets that wait for the link.
    early: Vec<Vec<u8>>,
}

struct Link {
    stream: TcpStream,
    received: Vec<u8>,
    waiting: Vec<u8>,
    is_closed: bool,
}

impl Link {
    fn new(stream: TcpStream) -> std::io::Result<Self> {
        stream.set_nonblocking(true)?;
        // Small packets do not wait to be sent with others.
        stream.set_nodelay(true)?;
        Ok(Self {
            stream,
            received: Vec::new(),
            waiting: Vec::new(),
            is_closed: false,
        })
    }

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

    fn split(&mut self) -> Vec<Vec<u8>> {
        let mut packets = Vec::new();
        let mut start = 0;
        while let Some(header) = self.received[start..].first_chunk::<HEADER>() {
            let size = u32::from_le_bytes(*header) as usize;
            if size > LARGEST_PACKET {
                // It does not speak the same language.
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

    /// Adds what arrived. Returns whether it is still open.
    fn read_events(&mut self, peer: Peer, events: &mut Vec<TransportEvent>) -> bool {
        let packets = self.receive().into_iter();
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
        let opening = self
            .opening
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(receiver) = opening else {
            return false;
        };
        let stream = match receiver.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Ok(Ok(stream)) => Link::new(stream).ok(),
            _ => None,
        };
        *opening = None;
        self.link = stream;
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

fn text(address: std::io::Result<SocketAddr>) -> String {
    address.map_or_else(|_| String::new(), |it| it.to_string())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::time::Instant;

    /// Waits for something to arrive.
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

    pub fn exchange(transport: &dyn Transport) {
        let mut server = transport.listen("127.0.0.1:0").unwrap();
        let mut clients = [0, 1].map(|_| transport.connect(&server.address()).unwrap());
        for (index, client) in clients.iter_mut().enumerate() {
            let packet = vec![index as u8; transport.largest_packet()];
            client.send(Peer::SERVER, &packet).unwrap();
            // A client that connects does it in the background.
            _ = client.receive();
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

    #[test]
    fn a_client_that_leaves_is_noticed() {
        let mut server = Tcp.listen("127.0.0.1:0").unwrap();
        let mut client = Tcp.connect(&server.address()).unwrap();
        client.send(Peer::SERVER, b"hello").unwrap();
        while client.address().is_empty() {
            _ = client.receive();
        }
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
}
