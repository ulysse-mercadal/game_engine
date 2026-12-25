//! Sends packets with what every system has: UDP and TCP.

mod tcp;
mod udp;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use network_types::{NetworkError, Transports};
use std::net::{SocketAddr, ToSocketAddrs};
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

/// Finds a machine, by its name or its number.
fn resolve(address: &str) -> Result<SocketAddr, NetworkError> {
    let mut found = address
        .to_socket_addrs()
        .map_err(|error| problem(address, &error))?;
    let first = found.next();
    first.ok_or_else(|| NetworkError::new(format!("`{address}` leads nowhere")))
}

fn problem(address: &str, error: &std::io::Error) -> NetworkError {
    NetworkError::new(format!("`{address}`: {error}"))
}
