//! The flashed external applications, read back from memory as Epsilon does.

use crate::memory::Memory;
use crate::profile::EXTERNAL_APP_SECTOR;
use crate::structures::{APP_HEADER_SIZE, AppHeader};

/// An application found by walking the external applications area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    /// Address of the start of the application (its header).
    pub address: u32,
    pub header: AppHeader,
    /// Name, if it is readable and entirely inside the applications area (otherwise Epsilon
    /// would refuse to display it).
    pub name: Option<String>,
}

/// Smallest address that is a multiple of a sector and is greater than or equal to `address`.
fn next_sector_aligned(address: u32) -> u32 {
    address
        .div_ceil(EXTERNAL_APP_SECTOR)
        .wrapping_mul(EXTERNAL_APP_SECTOR)
}

fn read_header(memory: &mut Memory, address: u32) -> Option<AppHeader> {
    let bytes: [u8; APP_HEADER_SIZE] = memory
        .read_bytes(address, APP_HEADER_SIZE as u32)
        .ok()?
        .try_into()
        .ok()?;
    let header = AppHeader::decode(&bytes);
    header.is_valid().then_some(header)
}

/// Name of the application, under the conditions Epsilon imposes: the address and every character
/// must lie in `[start, end)`.
fn read_name(
    memory: &mut Memory,
    app: u32,
    header: &AppHeader,
    start: u32,
    end: u32,
) -> Option<String> {
    let first = app.checked_add(header.name_offset)?;
    let mut bytes = Vec::new();
    let mut at = first;
    loop {
        if at < start || at >= end {
            return None;
        }
        let byte = memory.read_bytes(at, 1).ok()?[0];
        if byte == 0 {
            return Some(String::from_utf8_lossy(&bytes).into_owned());
        }
        bytes.push(byte);
        at += 1;
    }
}

/// Walks the area `[start, end)` as Epsilon does: the first application is at the start
/// of the area; the next one is at the end of the previous one (size written in its header)
/// rounded up to the 64 KiB sector; it stops at the first location without a valid header.
///
/// In exam mode, Epsilon hides all external applications.
///
/// Quirk reproduced: the header size does not include the copy of `.data`. An
/// application whose copy crosses a sector boundary therefore "loses" the
/// next one (see `LinkWarning::AppSizeMismatch`).
pub fn list_apps(memory: &mut Memory, start: u32, end: u32, exam_mode: bool) -> Vec<AppEntry> {
    let mut apps = Vec::new();
    if exam_mode {
        return apps;
    }
    let mut address = start;
    while let Some(header) = read_header(memory, address) {
        let name = read_name(memory, address, &header, start, end);
        let next = next_sector_aligned(address.wrapping_add(header.size));
        apps.push(AppEntry {
            address,
            header,
            name,
        });
        // Safeguards: Epsilon loops forever on a zero size; we stop.
        let room = u64::from(next) + APP_HEADER_SIZE as u64 <= u64::from(end);
        if next <= address || next < start || !room {
            break;
        }
        address = next;
    }
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sector_alignment_keeps_aligned_addresses() {
        assert_eq!(next_sector_aligned(0x9020_0000), 0x9020_0000);
        assert_eq!(next_sector_aligned(0x9020_0001), 0x9021_0000);
        assert_eq!(next_sector_aligned(0x9020_ffff), 0x9021_0000);
        assert_eq!(next_sector_aligned(0x9021_0000), 0x9021_0000);
    }
}
