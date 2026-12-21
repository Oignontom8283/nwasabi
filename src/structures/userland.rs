//! The `UserlandHeader` and the vector table that follows it.

use super::bytes::{put_text8, put_word, text8, word};

/// Magic of the `UserlandHeader` (at the start and at the end).
pub const USERLAND_HEADER_MAGIC: u32 = 0xdec0_edfe;
/// Size of the `UserlandHeader` (version with device name, Epsilon 22 and later).
pub const USERLAND_HEADER_SIZE: usize = 48;
/// Offset, from the `UserlandHeader`, of the userland function table (the "trampoline":
/// the flashing tool reads `drawString` at this place for apps).
pub const TRAMPOLINE_TABLE_OFFSET: u32 = USERLAND_HEADER_SIZE as u32 + 8;

/// What the userland publishes for apps: where the filesystem, the region
/// of external apps and the device name are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserlandHeader {
    pub header: u32,
    /// Kernel version expected by this userland.
    pub expected_software_version: String,
    /// Address in RAM of the filesystem and size of its buffer.
    pub storage_address: u32,
    pub storage_size: u32,
    /// Flash region of external apps `[start, end)`.
    pub external_apps_flash: (u32, u32),
    /// RAM region of external apps `[start, end)`.
    pub external_apps_ram: (u32, u32),
    /// Flash region of the device name `[start, end)`.
    pub device_name: (u32, u32),
    pub footer: u32,
}

impl UserlandHeader {
    pub fn is_valid(&self) -> bool {
        // Same check as the userland: magics in place and no null pointer.
        self.header == USERLAND_HEADER_MAGIC
            && self.footer == USERLAND_HEADER_MAGIC
            && self.storage_address != 0
            && self.storage_size != 0
            && self.external_apps_flash.0 != 0
            && self.external_apps_flash.1 != 0
            && self.external_apps_ram.0 != 0
            && self.external_apps_ram.1 != 0
            && self.device_name.0 != 0
            && self.device_name.1 != 0
    }

    pub fn encode(&self) -> [u8; USERLAND_HEADER_SIZE] {
        let mut out = [0u8; USERLAND_HEADER_SIZE];
        put_word(&mut out, 0, self.header);
        put_text8(&mut out, 4, &self.expected_software_version);
        let words = [
            self.storage_address,
            self.storage_size,
            self.external_apps_flash.0,
            self.external_apps_flash.1,
            self.external_apps_ram.0,
            self.external_apps_ram.1,
            self.device_name.0,
            self.device_name.1,
            self.footer,
        ];
        for (i, value) in words.into_iter().enumerate() {
            put_word(&mut out, 12 + 4 * i, value);
        }
        out
    }

    pub fn decode(bytes: &[u8; USERLAND_HEADER_SIZE]) -> Self {
        Self {
            header: word(bytes, 0),
            expected_software_version: text8(bytes, 4),
            storage_address: word(bytes, 12),
            storage_size: word(bytes, 16),
            external_apps_flash: (word(bytes, 20), word(bytes, 24)),
            external_apps_ram: (word(bytes, 28), word(bytes, 32)),
            device_name: (word(bytes, 36), word(bytes, 40)),
            footer: word(bytes, 44),
        }
    }
}

/// The three words that follow the `UserlandHeader`: start of the userland vector table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VectorTable {
    /// Initial value of the stack pointer.
    pub initial_stack: u32,
    /// Userland entry point (bit 0 set: Thumb).
    pub start: u32,
    /// `Ion::Display::drawString`, called by `eadk_display_draw_string` (bit 0 set).
    pub draw_string: u32,
}

impl VectorTable {
    pub fn encode(&self) -> [u8; 12] {
        let mut out = [0u8; 12];
        put_word(&mut out, 0, self.initial_stack);
        put_word(&mut out, 4, self.start);
        put_word(&mut out, 8, self.draw_string);
        out
    }

    pub fn decode(bytes: &[u8; 12]) -> Self {
        Self {
            initial_stack: word(bytes, 0),
            start: word(bytes, 4),
            draw_string: word(bytes, 8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words read at 0x9002_0000 in the official firmware 26.4.0 of the N0110.
    fn official_header() -> UserlandHeader {
        UserlandHeader {
            header: USERLAND_HEADER_MAGIC,
            expected_software_version: "26.4.0".into(),
            storage_address: 0x2000_657c,
            storage_size: 0xa800,
            external_apps_flash: (0x9020_0000, 0x903f_0000),
            external_apps_ram: (0x2001_18a4, 0x2003_7000),
            device_name: (0x903f_0000, 0x903f_0400),
            footer: USERLAND_HEADER_MAGIC,
        }
    }

    #[test]
    fn userland_header_round_trips_and_has_the_official_layout() {
        let header = official_header();
        let bytes = header.encode();
        assert_eq!(&bytes[..4], [0xfe, 0xed, 0xc0, 0xde]);
        assert_eq!(&bytes[4..12], b"26.4.0\0\0");
        assert_eq!(UserlandHeader::decode(&bytes), header);
        assert!(header.is_valid());
        assert_eq!(bytes.len(), 48);
    }

    #[test]
    fn userland_header_with_a_null_pointer_is_invalid() {
        let mut header = official_header();
        header.external_apps_ram.1 = 0;
        assert!(!header.is_valid());
    }

    #[test]
    fn vector_table_follows_the_header() {
        let table = VectorTable {
            initial_stack: 0x2003_eff8,
            start: 0x9002_0045,
            draw_string: 0x9002_0041,
        };
        assert_eq!(VectorTable::decode(&table.encode()), table);
        assert_eq!(TRAMPOLINE_TABLE_OFFSET, 0x38);
    }
}
