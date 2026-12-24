use std::io;
use std::path::Path;
use std::time::SystemTime;

/// Tells whether a file was written again.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    modified: SystemTime,
    size: u64,
}

impl Stamp {
    pub fn of(path: &Path) -> io::Result<Self> {
        let metadata = path.metadata()?;
        Ok(Self {
            modified: metadata.modified()?,
            size: metadata.len(),
        })
    }
}
