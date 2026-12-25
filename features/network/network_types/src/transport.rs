use crate::NetworkError;

engine_api::extension_point! {
    /// How packets go from a game to another.
    pub Transports("network.transports"): dyn Transport
}

/// A way to send packets, such as UDP.
pub trait Transport: Send + Sync {
    /// Name in scripts, such as `udp`.
    fn id(&self) -> &'static str;

    /// Whether every packet arrives, in order. The ones that are lost on the way are then sent
    /// again by the transport, and those that follow wait for them.
    fn is_stream(&self) -> bool;

    /// In bytes.
    fn largest_packet(&self) -> usize;

    /// Waits for others at an address, such as `0.0.0.0:7777`. It must not block.
    fn listen(&self, address: &str) -> Result<Box<dyn Endpoint>, NetworkError>;

    /// Goes to the one that listens at an address. It may take time, and must not block for
    /// more than a moment.
    fn connect(&self, address: &str) -> Result<Box<dyn Endpoint>, NetworkError>;
}

/// Someone at the other end, while the endpoint lives. A client only knows the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Peer(pub u64);

/// What a [`Transport`] opened. Nothing here blocks.
pub trait Endpoint: Send + Sync {
    /// Where it is, with the port that the system chose if it was asked to.
    fn address(&self) -> String;

    /// A packet for someone who is gone is lost.
    fn send(&mut self, peer: Peer, packet: &[u8]) -> Result<(), NetworkError>;

    /// What happened since the last call.
    fn receive(&mut self) -> Vec<TransportEvent>;

    /// Forgets someone.
    fn close(&mut self, peer: Peer);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportEvent {
    Packet(Peer, Vec<u8>),
    /// The transport knows that they are gone. Not all of them can.
    Closed(Peer),
}

impl Peer {
    /// The one that a client knows.
    pub const SERVER: Self = Self(0);
}
