//! Data that a file contains or refers to.

use base64::Engine;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use gltf::Document;
use gltf::buffer::Source;
use import_types::{ImportError, SourceFile};
use serde_json::Value;
use std::fmt::Display;
use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;

/// Some exporters leave out the `=` at the end.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// The data of a file, which can be in it or in others.
///
/// # Arguments
///
/// * `file` - The file.
/// * `document` - What is in the file.
/// * `blob` - The data at the end of a `.glb` file.
///
/// # Errors
///
/// Fails if some data cannot be read, or is shorter than it should be.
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

/// Paths of the buffers and the images that a file keeps in others.
///
/// # Arguments
///
/// * `file` - Where the file is on the disk.
///
/// # Errors
///
/// Fails if the file cannot be read, or if an address makes no sense.
pub fn related(file: &Path) -> Result<Vec<String>, ImportError> {
    let failed = |error: &dyn Display| ImportError::new(error.to_string());
    let json = read_json(file).map_err(|error| failed(&error))?;
    let content: Value = serde_json::from_slice(&json).map_err(|error| failed(&error))?;
    let lists = ["buffers", "images"].map(|name| content[name].as_array());
    let items = lists.into_iter().flatten().flatten();
    let addresses = items.filter_map(|item| item["uri"].as_str());
    let files = addresses.filter(|uri| !uri.starts_with("data:"));
    let paths = files.map(|uri| {
        let path = urlencoding::decode(uri).map_err(|error| failed(&error))?;
        Ok(path.into_owned())
    });
    paths.collect()
}

/// The description of a scene. In a `.glb` file it comes first, before data that can be
/// large: after `glTF`, the version and the length of the file, there are its own
/// length and its kind.
///
/// # Arguments
///
/// * `file` - Where the file is on the disk.
fn read_json(file: &Path) -> std::io::Result<Vec<u8>> {
    let mut file = File::open(file)?;
    let mut json = Vec::new();
    let mut header = [0; 20];
    let is_binary = file.read_exact(&mut header).is_ok() && header.starts_with(b"glTF");
    if is_binary {
        let length = u32::from_le_bytes([header[12], header[13], header[14], header[15]]);
        file.take(length.into()).read_to_end(&mut json)?;
    } else {
        file.rewind()?;
        file.read_to_end(&mut json)?;
    }
    Ok(json)
}

/// Reads another file, or data written in the address itself.
///
/// # Arguments
///
/// * `file` - The file.
/// * `uri` - The address.
///
/// # Errors
///
/// Fails if the address makes no sense, or if the file cannot be read.
pub fn read_uri(file: &SourceFile, uri: &str) -> Result<Vec<u8>, ImportError> {
    let invalid = || ImportError::new(format!("`{uri:.40}` is not a valid address"));
    if let Some(data) = uri.strip_prefix("data:") {
        let (_, encoded) = data.split_once(";base64,").ok_or_else(invalid)?;
        return BASE64.decode(encoded).map_err(|_| invalid());
    }
    let path = urlencoding::decode(uri).map_err(|_| invalid())?;
    file.read_neighbor(&path)
}
