//! Sends packets with what every system has: UDP and TCP.

mod search;
mod tcp;
mod udp;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use network_types::{NetworkError, Transports};
use std::net::SocketAddr;
use tcp::Tcp;
use udp::Udp;

#[derive(Default)]
struct SocketsPlugin;

export_plugin!(SocketsPlugin);

impl LogicPlugin for SocketsPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("network_sockets", env!("CARGO_PKG_VERSION")).depends_on("network")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<Transports>(Box::new(Udp));
        registrar.provide::<Transports>(Box::new(Tcp));
    }
}

/// Tells which address does not work.
///
/// # Arguments
///
/// * `address` - The address.
/// * `error` - What the system answered.
fn problem(address: &str, error: &std::io::Error) -> NetworkError {
    NetworkError::new(format!("`{address}`: {error}"))
}

/// An address as a text, empty if the system does not give one.
///
/// # Arguments
///
/// * `address` - The address.
fn text(address: std::io::Result<SocketAddr>) -> String {
    address.map_or_else(|_| String::new(), |it| it.to_string())
}
