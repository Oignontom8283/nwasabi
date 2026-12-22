//! The header of a flashed external app.

use super::bytes::{put_word, word};

/// Magic of the app header (at the start and at the end).
pub const APP_MAGIC: u32 = 0xdec0_beba;
/// Size of the app header.
pub const APP_HEADER_SIZE: usize = 32;

/// The first 32 bytes of a flashed app, written by the flashing tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppHeader {
    pub header: u32,
    pub api_level: u32,
    /// Position of the name (zero-terminated string), from the start of the app.
    pub name_offset: u32,
    pub icon_size: u32,
    pub icon_offset: u32,
    /// Position of the entry point (the system adds the Thumb bit).
    pub entry_offset: u32,
    /// Size of the app according to the header: end of the constants, without the copy of `.data`.
    pub size: u32,
    pub footer: u32,
}

impl AppHeader {
    pub fn is_valid(&self) -> bool {
        self.header == APP_MAGIC && self.footer == APP_MAGIC
    }

    pub fn encode(&self) -> [u8; APP_HEADER_SIZE] {
        let mut out = [0u8; APP_HEADER_SIZE];
        let words = [
            self.header,
            self.api_level,
            self.name_offset,
            self.icon_size,
            self.icon_offset,
            self.entry_offset,
            self.size,
            self.footer,
        ];
        for (i, value) in words.into_iter().enumerate() {
            put_word(&mut out, 4 * i, value);
        }
        out
    }

    pub fn decode(bytes: &[u8; APP_HEADER_SIZE]) -> Self {
        Self {
            header: word(bytes, 0),
            api_level: word(bytes, 4),
            name_offset: word(bytes, 8),
            icon_size: word(bytes, 12),
            icon_offset: word(bytes, 16),
            entry_offset: word(bytes, 20),
            size: word(bytes, 24),
            footer: word(bytes, 28),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_header_round_trips() {
        let header = AppHeader {
            header: APP_MAGIC,
            api_level: 0,
            name_offset: 0x20,
            icon_size: 0x15f1,
            icon_offset: 0x2b,
            entry_offset: 0x1628,
            size: 0x1bec,
            footer: APP_MAGIC,
        };
        let bytes = header.encode();
        assert_eq!(&bytes[..4], [0xba, 0xbe, 0xc0, 0xde]);
        assert_eq!(AppHeader::decode(&bytes), header);
        assert!(header.is_valid());
    }

    #[test]
    fn missing_magic_makes_an_app_header_invalid() {
        let blank = AppHeader::decode(&[0xff; APP_HEADER_SIZE]);
        assert!(!blank.is_valid());
    }
}
