//! What the editor and `engine-mcp` say to each other: one JSON value on each line.

use crate::host::to_hex;
use hmac::{Hmac, KeyInit, Mac};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::io::{self, BufRead, Read, Write};

/// The longest line, in bytes. A picture of a large window fits.
const LONGEST: u64 = 64 * 1024 * 1024;

/// The first line, from the program: a text that never comes twice.
#[derive(Debug, Serialize, Deserialize)]
pub struct Greeting {
    pub challenge: String,
}

/// The answer of the editor, which only those who know the token can make.
#[derive(Debug, Serialize, Deserialize)]
pub struct Proof {
    pub proof: String,
}

/// Then who the program is.
#[derive(Debug, Serialize, Deserialize)]
pub struct Hello {
    /// See [`Place`](crate::Place).
    pub token: String,
    /// Name of the AI, for the user.
    pub name: String,
}

/// What the editor answers to a call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub content: Vec<Content>,
    #[serde(rename = "isError")]
    pub is_error: bool,
}

/// As the protocol has it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Content {
    Text {
        text: String,
    },
    Image {
        /// In base 64.
        data: String,
        #[serde(rename = "mimeType")]
        mime_type: String,
    },
}

impl Reply {
    /// An answer to a call that worked.
    ///
    /// # Arguments
    ///
    /// * `text` - What the AI reads.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            content: vec![Content::Text { text: text.into() }],
            is_error: false,
        }
    }

    /// An answer to a call that failed.
    ///
    /// # Arguments
    ///
    /// * `text` - What the AI reads, to understand what to change.
    pub fn error(text: impl Into<String>) -> Self {
        Self {
            is_error: true,
            ..Self::text(text)
        }
    }
}

/// What shows that one knows the token, without telling it.
///
/// # Arguments
///
/// * `token` - What both sides know.
/// * `challenge` - What the other side asked to sign.
///
/// # Errors
///
/// Fails if the token cannot be used as a key.
pub fn prove(token: &str, challenge: &str) -> io::Result<String> {
    Ok(to_hex(&signed(token, challenge)?.finalize().into_bytes()))
}

/// Whether the other side knows the token.
///
/// # Arguments
///
/// * `token` - What both sides know.
/// * `challenge` - What it was asked to sign.
/// * `proof` - What it answered.
pub fn is_proof(token: &str, challenge: &str, proof: &str) -> bool {
    prove(token, challenge).is_ok_and(|expected| expected == proof)
}

/// Signs the challenge with the token.
///
/// # Arguments
///
/// * `token` - What both sides know.
/// * `challenge` - What to sign.
fn signed(token: &str, challenge: &str) -> io::Result<Hmac<Sha256>> {
    let mut signed = Hmac::<Sha256>::new_from_slice(token.as_bytes()).map_err(io::Error::other)?;
    signed.update(challenge.as_bytes());
    Ok(signed)
}

/// Writes a value as JSON, on its own line.
///
/// # Arguments
///
/// * `to` - Where to write.
/// * `value` - What to write.
///
/// # Errors
///
/// Fails if the value cannot be written.
pub fn send(to: &mut impl Write, value: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    to.write_all(&line)?;
    to.flush()
}

/// Reads the value of the next line. `None` at the end.
///
/// # Arguments
///
/// * `from` - Where to read.
///
/// # Errors
///
/// Fails if the line cannot be read, is too long, or is not such a value.
pub fn receive<T: DeserializeOwned>(from: &mut impl BufRead) -> io::Result<Option<T>> {
    let mut line = Vec::new();
    if from.take(LONGEST).read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(&line)?))
}
