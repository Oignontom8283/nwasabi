//! The `SlotInfo`: 16 bytes at the very start of SRAM that point to the headers of the active slot.

use super::bytes::{put_word, word};

/// Magic of the `SlotInfo` (at the start and at the end).
pub const SLOT_INFO_MAGIC: u32 = 0xefee_dbba;
/// Size of the `SlotInfo`.
pub const SLOT_INFO_SIZE: usize = 16;

/// Points to the `KernelHeader` and the `UserlandHeader` of the slot that is running.
///
/// It is the entry point for apps that look for information about the OS: it is
/// always at the first address of SRAM, which depends on the model (`0x2000_0000` or
/// `0x2400_0000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotInfo {
    pub header: u32,
    pub kernel_header: u32,
    pub userland_header: u32,
    pub footer: u32,
}

impl SlotInfo {
    pub fn new(kernel_header: u32, userland_header: u32) -> Self {
        Self {
            header: SLOT_INFO_MAGIC,
            kernel_header,
            userland_header,
            footer: SLOT_INFO_MAGIC,
        }
    }

    pub fn is_valid(&self) -> bool {
        self.header == SLOT_INFO_MAGIC && self.footer == SLOT_INFO_MAGIC
    }

    pub fn encode(&self) -> [u8; SLOT_INFO_SIZE] {
        let mut out = [0u8; SLOT_INFO_SIZE];
        for (i, value) in [
            self.header,
            self.kernel_header,
            self.userland_header,
            self.footer,
        ]
        .into_iter()
        .enumerate()
        {
            put_word(&mut out, 4 * i, value);
        }
        out
    }

    pub fn decode(bytes: &[u8; SLOT_INFO_SIZE]) -> Self {
        Self {
            header: word(bytes, 0),
            kernel_header: word(bytes, 4),
            userland_header: word(bytes, 8),
            footer: word(bytes, 12),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_info_layout_matches_the_firmware() {
        let info = SlotInfo::new(0x9000_0008, 0x9002_0000);
        let bytes = info.encode();
        // Magic in little-endian: ba db ee ef.
        assert_eq!(&bytes[..4], [0xba, 0xdb, 0xee, 0xef]);
        assert_eq!(SlotInfo::decode(&bytes), info);
        assert!(info.is_valid());
    }

    #[test]
    fn a_damaged_slot_info_is_not_valid() {
        let mut info = SlotInfo::new(1, 2);
        info.footer = 0;
        assert!(!info.is_valid());
    }
}
