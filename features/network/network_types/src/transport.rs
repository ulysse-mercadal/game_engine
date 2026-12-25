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
    ///
    /// # Arguments
    ///
    /// * `address` - Where to wait.
    ///
    /// # Errors
    ///
    /// Fails if nobody can listen at this address, for example because someone already
    /// does.
    fn listen(&self, address: &str) -> Result<Box<dyn Endpoint>, NetworkError>;

    /// Goes to the one that listens at an address. It may take time, and must not block for
    /// more than a moment.
    ///
    /// # Arguments
    ///
    /// * `address` - The address of the server.
    ///
    /// # Errors
    ///
    /// Fails if the transport already knows that it cannot connect. What it only learns
    /// later, such as an address that makes no sense, comes from [`Endpoint::receive`]
    /// as [`TransportEvent::Closed`].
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
    ///
    /// # Arguments
    ///
    /// * `peer` - Who gets it.
    /// * `packet` - The packet, not larger than [`Transport::largest_packet`].
    ///
    /// # Errors
    ///
    /// Fails if this end can no longer send.
    fn send(&mut self, peer: Peer, packet: &[u8]) -> Result<(), NetworkError>;

    /// What happened since the last call.
    fn receive(&mut self) -> Vec<TransportEvent>;

    /// Forgets someone.
    ///
    /// # Arguments
    ///
    /// * `peer` - The one to forget.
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
