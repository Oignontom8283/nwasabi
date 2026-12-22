//! `.nfs` — Nwasabi File System: the calculator files (Python scripts, settings...).
//!
//! ```json
//! { "nfs": 1, "capacity": 43008, "files": [ { "name": "main.py", "content": "…" } ] }
//! ```
//!
//! The files are in the order of the calculator's buffer. The format describes files, not
//! the raw image of the buffer: it can therefore be reloaded on any model or firmware.

use super::{base64, field, number, text};
use crate::json::{self, Value, ValueExt};
use crate::storage::Fs;
use crate::storage::records;

/// Version of the format.
pub const VERSION: u64 = 1;

/// Saves the files of `fs`.
pub fn export(fs: &mut Fs<'_>) -> Result<Value, String> {
    let listing = fs.list().map_err(|e| e.to_string())?;
    if let Some(offset) = listing.corrupt_at {
        return Err(format!(
            "filesystem damaged at byte {offset}: nothing is exported"
        ));
    }
    let stats = fs.stats().map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    for info in &listing.files {
        let body = fs.read(&info.name).map_err(|e| e.to_string())?;
        files.push(
            Value::object()
                .with("name", info.name.as_str())
                .with("content", json::base64_encode(&body)),
        );
    }
    Ok(Value::object()
        .with("nfs", VERSION)
        .with("capacity", stats.total)
        .with("files", files))
}

/// The files of a document, checked.
pub fn parse(document: &Value) -> Result<Vec<(String, Vec<u8>)>, String> {
    let version = number(document, "nfs")
        .map_err(|_| "this is not a .nfs file (missing `nfs` field)".to_owned())?;
    if version != VERSION {
        return Err(format!(
            "version {version} is not supported (only {VERSION} is)"
        ));
    }
    let list = field(document, "files")?
        .as_array()
        .ok_or("`files`: a list is expected")?;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for (i, entry) in list.iter().enumerate() {
        let at = |m: String| format!("files[{i}]: {m}");
        let name = text(entry, "name").map_err(at)?.to_owned();
        let body = base64(entry, "content").map_err(at)?;
        records::check_name(&name).map_err(|e| at(e.to_string()))?;
        if body.len() > 65_535 {
            return Err(at("file too large for a record".into()));
        }
        if files.iter().any(|(n, _)| *n == name) {
            return Err(at(format!("duplicate name: {name}")));
        }
        files.push((name, body));
    }
    Ok(files)
}

/// Loads the files of the document into `fs`. With `replace`, all existing files are first
/// deleted; otherwise, those with the same name are replaced and the others kept. If the operation fails (no more
/// room...), `fs` is put back in the state it was in. Returns the number of files loaded.
pub fn import(fs: &mut Fs<'_>, document: &Value, replace: bool) -> Result<usize, String> {
    let files = parse(document)?;
    let before = fs.raw().map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        if replace {
            let listing = fs.list().map_err(|e| e.to_string())?;
            for info in listing.files {
                fs.remove(&info.name).map_err(|e| e.to_string())?;
            }
        }
        for (name, body) in &files {
            fs.write(name, body).map_err(|e| format!("{name}: {e}"))?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        fs.restore_raw(&before).map_err(|e| e.to_string())?;
        return Err(error);
    }
    Ok(files.len())
}
