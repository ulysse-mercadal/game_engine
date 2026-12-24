//! Data that a file contains or refers to.

use base64::Engine;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use gltf::Document;
use gltf::buffer::Source;
use import_types::{ImportError, SourceFile};

/// Some exporters leave out the `=` at the end.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

pub fn read_buffers(
    file: &SourceFile,
    document: &Document,
    mut blob: Option<Vec<u8>>,
) -> Result<Vec<Vec<u8>>, ImportError> {
    let buffers = document.buffers().map(|buffer| {
        let content = match buffer.source() {
            Source::Uri(uri) => read_uri(file, uri)?,
            Source::Bin => blob.take().unwrap_or_default(),
        };
        if content.len() < buffer.length() {
            let message = format!("the buffer {} is cut short", buffer.index());
            return Err(ImportError::new(message));
        }
        Ok(content)
    });
    buffers.collect()
}

/// Reads another file, or data written in the address itself.
pub fn read_uri(file: &SourceFile, uri: &str) -> Result<Vec<u8>, ImportError> {
    let invalid = || ImportError::new(format!("`{uri:.40}` is not a valid address"));
    if let Some(data) = uri.strip_prefix("data:") {
        let (_, encoded) = data.split_once(";base64,").ok_or_else(invalid)?;
        return BASE64.decode(encoded).map_err(|_| invalid());
    }
    let path = urlencoding::decode(uri).map_err(|_| invalid())?;
    file.read_neighbor(&path)
}
