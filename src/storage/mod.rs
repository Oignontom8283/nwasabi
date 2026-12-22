//! The calculator's filesystem, seen from the host.
//!
//! On the device, files live in a RAM buffer (see [`records`]) that the system and
//! apps read and modify directly. nwasabi therefore keeps **no copy** of it:
//! each operation reads the buffer again from the emulated memory, and host writes
//! modify it in place. The host only acts between two calls to `Emulator::run`, so never in the
//! middle of an instruction: its changes are atomic for the app.

pub mod records;

use thiserror::Error;

use crate::memory::{Memory, MemoryError};

use records::Record;

/// What can fail when handling files.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FsError {
    #[error("file not found: {0}")]
    NotFound(String),
    #[error("the file already exists: {0}")]
    Exists(String),
    /// The name must have the form `name.extension`, without a zero byte.
    #[error("invalid name (expected name.extension): {0:?}")]
    InvalidName(String),
    /// The buffer is damaged at this position (often by the app): reading what
    /// comes before is possible, writing is refused.
    #[error("filesystem damaged at byte {offset}")]
    Corrupt { offset: usize },
    /// Not enough room: `needed` bytes requested for the record.
    #[error("not enough room: {needed} bytes requested, {available} free")]
    NoSpace { needed: usize, available: usize },
    /// A record cannot exceed 65,535 bytes.
    #[error("file too large for a record")]
    TooLarge,
    #[error(transparent)]
    Memory(#[from] MemoryError),
}

/// Kind of file, from its extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileKind {
    /// Python script (`.py`): the body is an "automatically imported" byte, then the text.
    Python,
    /// System settings (`.sys`): not to be deleted.
    System,
    /// Everything else (formats that are unstable from one version to another): treated as bytes.
    Other(String),
}

impl FileKind {
    fn of(name: &str) -> Self {
        match name.rsplit_once('.').map(|(_, ext)| ext) {
            Some("py") => Self::Python,
            Some("sys") => Self::System,
            Some(ext) => Self::Other(ext.to_owned()),
            None => Self::Other(String::new()),
        }
    }
}

/// A file of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    pub name: String,
    pub kind: FileKind,
    /// Size of the body, in bytes.
    pub size: usize,
    /// Position of the record in the buffer.
    pub offset: usize,
}

impl FileInfo {
    fn of(record: &Record) -> Self {
        Self {
            kind: FileKind::of(&record.name),
            name: record.name.clone(),
            size: record.body_len,
            offset: record.offset,
        }
    }
}

/// The list of files and the state of the buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub files: Vec<FileInfo>,
    /// Position where the buffer is damaged, if it is.
    pub corrupt_at: Option<usize>,
}

/// Buffer usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    /// Size of the buffer.
    pub total: usize,
    /// Bytes used, end marker included.
    pub used: usize,
    pub free: usize,
    pub records: usize,
}

/// Python script as the user sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonSource {
    /// The script is imported automatically when the interpreter starts.
    pub auto_import: bool,
    pub text: String,
}

/// Where the filesystem is, and what to remember from one call to the next.
#[derive(Debug, Clone)]
pub struct Storage {
    /// Address of the buffer (just after the leading magic).
    buffer_address: u32,
    size: u32,
    last_hash: u64,
    generation: u64,
}

impl Storage {
    /// `magic_address`: address of the leading magic; `size`: size of the buffer that follows it.
    pub fn new(magic_address: u32, size: u32) -> Self {
        Self {
            buffer_address: magic_address + 4,
            size,
            last_hash: 0,
            generation: 0,
        }
    }

    /// Range `[start, end)` of the buffer, leading magic included.
    pub fn range(&self) -> (u32, u32) {
        (self.buffer_address - 4, self.buffer_address + self.size)
    }

    /// Gives access to the operations, on the device's memory.
    pub fn with<'a>(&'a mut self, memory: &'a mut Memory) -> Fs<'a> {
        Fs {
            storage: self,
            memory,
        }
    }
}

/// The operations on files.
pub struct Fs<'a> {
    storage: &'a mut Storage,
    memory: &'a mut Memory,
}

fn fnv1a(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

impl Fs<'_> {
    /// A copy of the buffer as it is in memory.
    pub fn raw(&mut self) -> Result<Vec<u8>, FsError> {
        Ok(self
            .memory
            .read_bytes(self.storage.buffer_address, self.storage.size)?)
    }

    /// Replaces the buffer, writing only the part that changes.
    fn store(&mut self, old: &[u8], new: &[u8]) -> Result<(), FsError> {
        let Some(first) = old.iter().zip(new).position(|(a, b)| a != b) else {
            return Ok(());
        };
        let last = old
            .iter()
            .zip(new)
            .rposition(|(a, b)| a != b)
            .unwrap_or(first);
        let start = self.storage.buffer_address + first as u32;
        self.memory.write_bytes(start, &new[first..=last])?;
        Ok(())
    }

    /// Puts the buffer back in a state read with [`Fs::raw`] (to undo an operation that failed halfway).
    pub fn restore_raw(&mut self, raw: &[u8]) -> Result<(), FsError> {
        let current = self.raw()?;
        if raw.len() != current.len() {
            return Err(FsError::Corrupt { offset: 0 });
        }
        self.store(&current, raw)
    }

    pub fn list(&mut self) -> Result<Listing, FsError> {
        let parsed = records::parse(&self.raw()?);
        Ok(Listing {
            files: parsed.records.iter().map(FileInfo::of).collect(),
            corrupt_at: parsed.corrupt_at,
        })
    }

    pub fn stats(&mut self) -> Result<Stats, FsError> {
        let buffer = self.raw()?;
        let parsed = records::parse(&buffer);
        Ok(Stats {
            total: buffer.len(),
            used: parsed.used,
            free: buffer.len() - parsed.used,
            records: parsed.records.len(),
        })
    }

    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, FsError> {
        records::read(&self.raw()?, name)
    }

    /// Creates or replaces a file.
    pub fn write(&mut self, name: &str, body: &[u8]) -> Result<(), FsError> {
        let old = self.raw()?;
        let new = records::write(&old, name, body)?;
        self.store(&old, &new)
    }

    pub fn remove(&mut self, name: &str) -> Result<(), FsError> {
        let old = self.raw()?;
        let new = records::remove(&old, name)?;
        self.store(&old, &new)
    }

    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), FsError> {
        let old = self.raw()?;
        let new = records::rename(&old, from, to)?;
        self.store(&old, &new)
    }

    /// Reads a Python script.
    pub fn read_python(&mut self, name: &str) -> Result<PythonSource, FsError> {
        let body = self.read(name)?;
        let (flag, text) = body.split_first().map_or((0, &[][..]), |(f, t)| (*f, t));
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        Ok(PythonSource {
            auto_import: flag != 0,
            text: String::from_utf8_lossy(&text[..end]).into_owned(),
        })
    }

    /// Writes a Python script (import byte, text, final zero).
    pub fn write_python(&mut self, name: &str, source: &PythonSource) -> Result<(), FsError> {
        let mut body = vec![u8::from(source.auto_import)];
        body.extend_from_slice(source.text.as_bytes());
        body.push(0);
        self.write(name, &body)
    }

    /// Number that increases each time the buffer has changed since the last call, whether
    /// by the host or by the app. (Changes are detected at the call: two
    /// modifications between two calls count only as one.)
    pub fn generation(&mut self) -> Result<u64, FsError> {
        let hash = fnv1a(&self.raw()?);
        if hash != self.storage.last_hash {
            self.storage.last_hash = hash;
            self.storage.generation += 1;
        }
        Ok(self.storage.generation)
    }
}
