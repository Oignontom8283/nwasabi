//! `.nfd` — Nwasabi Flash Data: bytes to place at addresses of the external flash.
//!
//! ```json
//! { "nfd": 1, "active_slot": "a", "segments": [ { "name": "khi120ab.tar", "address": "0x90400000", "content": "…" } ] }
//! ```
//!
//! Some apps do not fit in their own file: they read, at a fixed
//! flash address, a big program or data that is flashed separately. A `.nfd` gathers
//! these pieces, each with its address, and is loaded with the app. `active_slot` (optional,
//! `"a"` or `"b"`) says which firmware slot the device must run, when the segments occupy the other.

use super::{base64, field, number, text};
use crate::json::{self, Value, ValueExt};
use crate::profile::{EXTERNAL_FLASH_BASE, EXTERNAL_FLASH_SIZE, Slot};

/// Version of the format.
pub const VERSION: u64 = 1;
/// Maximum number of segments in a document.
pub const MAX_SEGMENTS: usize = 64;

/// Bytes to write starting at `address`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// Informative name (usually that of the original file).
    pub name: String,
    pub address: u32,
    pub data: Vec<u8>,
}

impl Segment {
    /// Address of the first byte after the segment.
    pub fn end(&self) -> u32 {
        self.address + self.data.len() as u32
    }
}

/// Checks that a segment fits in the external flash.
pub fn check(segment: &Segment) -> Result<(), String> {
    let flash_end = EXTERNAL_FLASH_BASE + EXTERNAL_FLASH_SIZE;
    if segment.data.is_empty() {
        return Err("empty content".into());
    }
    let end = u64::from(segment.address) + segment.data.len() as u64;
    if segment.address < EXTERNAL_FLASH_BASE || end > u64::from(flash_end) {
        return Err(format!(
            "0x{:08x}..0x{end:08x} is outside the external flash (0x{EXTERNAL_FLASH_BASE:08x}..0x{flash_end:08x})",
            segment.address
        ));
    }
    Ok(())
}

/// Checks a list of segments: each one inside the flash, and none overlapping another.
pub fn check_all(segments: &[Segment]) -> Result<(), String> {
    if segments.len() > MAX_SEGMENTS {
        return Err(format!("at most {MAX_SEGMENTS} segments"));
    }
    for (i, segment) in segments.iter().enumerate() {
        check(segment).map_err(|e| format!("segments[{i}]: {e}"))?;
        for (j, other) in segments.iter().enumerate().take(i) {
            if segment.address < other.end() && other.address < segment.end() {
                return Err(format!("segments[{i}]: overlaps segments[{j}]"));
            }
        }
    }
    Ok(())
}

/// Saves segments.
pub fn export(segments: &[Segment]) -> Value {
    let list: Vec<Value> = segments
        .iter()
        .map(|s| {
            Value::object()
                .with("name", s.name.as_str())
                .with("address", format!("0x{:08x}", s.address))
                .with("content", json::base64_encode(&s.data))
        })
        .collect();
    Value::object().with("nfd", VERSION).with("segments", list)
}

/// The slot that the document asks to run, if it asks for one.
pub fn active_slot(document: &Value) -> Result<Option<Slot>, String> {
    match document.get("active_slot") {
        None | Some(Value::Null) => Ok(None),
        Some(value) => match value.as_str() {
            Some("a") => Ok(Some(Slot::A)),
            Some("b") => Ok(Some(Slot::B)),
            _ => Err("`active_slot`: `a` or `b` is expected".into()),
        },
    }
}

/// The segments of a document, checked. The address is written as a number or a string (`"0x90400000"`).
pub fn parse(document: &Value) -> Result<Vec<Segment>, String> {
    let version = number(document, "nfd")
        .map_err(|_| "this is not a .nfd file (missing `nfd` field)".to_owned())?;
    if version != VERSION {
        return Err(format!(
            "version {version} is not supported (only {VERSION} is)"
        ));
    }
    let list = field(document, "segments")?
        .as_array()
        .ok_or("`segments`: a list is expected")?;
    let mut segments = Vec::new();
    for (i, entry) in list.iter().enumerate() {
        let at = |m: String| format!("segments[{i}]: {m}");
        let address = field(entry, "address")
            .map_err(at)?
            .as_u32()
            .ok_or_else(|| at("`address`: an address is expected (number or `0x...`)".into()))?;
        let name = match entry.get("name") {
            Some(_) => text(entry, "name").map_err(at)?.to_owned(),
            None => String::new(),
        };
        let data = base64(entry, "content").map_err(at)?;
        segments.push(Segment {
            name,
            address,
            data,
        });
    }
    check_all(&segments)?;
    Ok(segments)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(address: u32, len: usize) -> Segment {
        Segment {
            name: "x".into(),
            address,
            data: vec![7; len],
        }
    }

    #[test]
    fn a_document_round_trips() {
        let segments = vec![segment(0x9040_0000, 5), segment(0x9026_0000, 3)];
        assert_eq!(parse(&export(&segments)).unwrap(), segments);
    }

    #[test]
    fn addresses_can_be_numbers() {
        let doc = Value::object().with("nfd", 1u64).with(
            "segments",
            vec![
                Value::object()
                    .with("address", 0x9040_0000u32)
                    .with("content", json::base64_encode(&[1, 2])),
            ],
        );
        assert_eq!(parse(&doc).unwrap()[0].address, 0x9040_0000);
    }

    #[test]
    fn segments_outside_the_flash_are_refused() {
        assert!(check(&segment(0x2000_0000, 4)).is_err());
        assert!(check(&segment(0x907f_fffe, 4)).is_err());
        assert!(check(&segment(0x907f_fffc, 4)).is_ok());
        assert!(check(&segment(0x9040_0000, 0)).is_err());
    }

    #[test]
    fn overlapping_segments_are_refused() {
        let err = check_all(&[segment(0x9040_0000, 16), segment(0x9040_0008, 16)]).unwrap_err();
        assert!(err.contains("overlaps"), "{err}");
        check_all(&[segment(0x9040_0000, 16), segment(0x9040_0010, 16)]).unwrap();
    }

    #[test]
    fn a_wrong_document_is_explained() {
        let err = parse(&Value::object().with("nfs", 1u64)).unwrap_err();
        assert!(err.contains(".nfd"), "{err}");
    }
}
