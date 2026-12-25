//! What a session is open with.

use engine_api::{Extension, Extensions, Launch};
use network_types::{Endpoint, NetworkError, Transport, Transports};

/// A way to talk with others that is open.
pub(super) struct Door {
    /// The id of its transport.
    pub(super) transport: String,
    pub(super) endpoint: Box<dyn Endpoint>,
    pub(super) is_stream: bool,
    pub(super) largest_packet: usize,
}

impl Door {
    /// Opens a transport, to wait for others or to join them.
    ///
    /// # Arguments
    ///
    /// * `launch` - How the game is played.
    /// * `wanted` - Name of the transport.
    /// * `extensions` - Where the plugins are.
    pub(super) fn open(
        launch: &Launch,
        wanted: &str,
        extensions: &Extensions,
    ) -> Result<Self, NetworkError> {
        let transport = find_transport(wanted, extensions)?;
        let opened = transport.call(|transport| {
            let endpoint = match launch {
                Launch::Host(address) => transport.listen(address)?,
                Launch::Join(address) => transport.connect(address)?,
                Launch::Alone => return Err(NetworkError::new("nobody else plays")),
            };
            Ok(Self {
                transport: wanted.to_owned(),
                endpoint,
                is_stream: transport.is_stream(),
                largest_packet: transport.largest_packet(),
            })
        });
        let stopped = || Err(NetworkError::new("the plugin of the transport stopped"));
        opened.unwrap_or_else(stopped)
    }
}

/// The transport that has a name.
///
/// # Arguments
///
/// * `wanted` - The name.
/// * `extensions` - Where the plugins are.
pub(super) fn find_transport<'a>(
    wanted: &str,
    extensions: &'a Extensions,
) -> Result<Extension<'a, dyn Transport>, NetworkError> {
    let mut transports = extensions.get::<Transports>();
    let transport = transports.find(|it| it.call(|it| it.id() == wanted) == Some(true));
    transport.ok_or_else(|| NetworkError::new(format!("there is no transport `{wanted}`")))
}
