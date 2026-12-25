//! Finds where the server of a game can listen.

use std::hash::{BuildHasher, Hasher, RandomState};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, UdpSocket};

/// How many times each way of choosing a port is tried.
const TRIES: usize = 20;
/// Where Linux starts when it chooses a port. Windows and macOS start higher.
const FIRST_PORT: u16 = 32768;

/// A way of choosing a port.
type Choice = fn() -> Option<u16>;

/// A port of this computer that no program uses, neither with TCP nor with UDP: the protocol
/// can go from one to the other during the game.
///
/// Windows keeps ranges of hundreds of ports for itself, which are not the same for TCP and
/// for UDP, and gives ports one after the other. All those that it gives for TCP can then be
/// refused for UDP. This is why UDP is asked too, then ports that are far from each other.
pub fn free_port() -> Option<u16> {
    find_port(&[given_by_tcp, given_by_udp, anywhere], |port| {
        is_free_for_tcp(port) && is_free_for_udp(port)
    })
}

/// The first port that is free. Each choice is tried in turn.
///
/// # Arguments
///
/// * `choices` - Ways of choosing a port, which can give one that is not free.
/// * `is_free` - Whether a server could listen to a port.
fn find_port(choices: &[Choice], is_free: impl Fn(u16) -> bool) -> Option<u16> {
    let rounds = (0..TRIES).flat_map(|_| choices);
    rounds
        .filter_map(|choose| choose())
        .find(|port| is_free(*port))
}

fn given_by_tcp() -> Option<u16> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    listener.local_addr().ok().as_ref().map(SocketAddr::port)
}

fn given_by_udp() -> Option<u16> {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    socket.local_addr().ok().as_ref().map(SocketAddr::port)
}

fn anywhere() -> Option<u16> {
    let random = RandomState::new().build_hasher().finish();
    Some(FIRST_PORT | (random as u16))
}

/// Whether a TCP server can listen to a port of this computer.
///
/// # Arguments
///
/// * `port` - Anything but 0, which means any port.
fn is_free_for_tcp(port: u16) -> bool {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok()
}

/// Whether a UDP server can listen to a port of this computer.
///
/// # Arguments
///
/// * `port` - Anything but 0, which means any port.
fn is_free_for_udp(port: u16) -> bool {
    UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU16, Ordering};

    #[test]
    fn a_free_port_is_free_for_both() {
        let port = free_port().unwrap();
        assert!(port > 0 && is_free_for_tcp(port) && is_free_for_udp(port));
    }

    #[test]
    fn a_port_is_found_next_to_those_that_the_system_keeps() {
        static FOR_TCP: AtomicU16 = AtomicU16::new(50_000);
        static FOR_UDP: AtomicU16 = AtomicU16::new(60_000);
        let one_after_the_other: [Choice; 2] = [
            || Some(FOR_TCP.fetch_add(1, Ordering::Relaxed)),
            || Some(FOR_UDP.fetch_add(1, Ordering::Relaxed)),
        ];
        let is_free = |port| !matches!(port, 50_000..=50_999 | 60_000..=60_999);
        assert_eq!(find_port(&one_after_the_other, is_free), None);
        let [tcp, udp] = one_after_the_other;
        let port = find_port(&[tcp, udp, anywhere], is_free).unwrap();
        assert!(port >= FIRST_PORT && is_free(port));
    }

    #[test]
    fn nothing_is_found_when_all_are_taken() {
        assert_eq!(find_port(&[anywhere], |_| false), None);
    }
}
