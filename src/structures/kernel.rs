//! Slot security header and `KernelHeader`.

use super::bytes::{put_text8, put_word, text8, word};

/// Magic of the `KernelHeader` (at the start and at the end).
pub const KERNEL_HEADER_MAGIC: u32 = 0xdec0_0df0;
/// Size of the `KernelHeader`.
pub const KERNEL_HEADER_SIZE: usize = 24;
/// Size of the security header that precedes the `KernelHeader`.
pub const SLOT_HEADER_SIZE: usize = 8;

/// The first 8 bytes of a slot: protection against rollback and signed size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotHeader {
    /// Security level: a firmware with a lower level than the installed one is refused.
    pub security_level: u32,
    /// Size of the signed payload (kernel and userland) that follows these 8 bytes.
    pub payload_length: u32,
}

impl SlotHeader {
    pub fn encode(&self) -> [u8; SLOT_HEADER_SIZE] {
        let mut out = [0u8; SLOT_HEADER_SIZE];
        put_word(&mut out, 0, self.security_level);
        put_word(&mut out, 4, self.payload_length);
        out
    }

    pub fn decode(bytes: &[u8; SLOT_HEADER_SIZE]) -> Self {
        Self {
            security_level: word(bytes, 0),
            payload_length: word(bytes, 4),
        }
    }
}

/// Kernel version and commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelHeader {
    pub header: u32,
    /// Epsilon version, for example `26.4.0`.
    pub software_version: String,
    /// Build commit identifier.
    pub commit_hash: String,
    pub footer: u32,
}

impl KernelHeader {
    pub fn new(software_version: &str, commit_hash: &str) -> Self {
        Self {
            header: KERNEL_HEADER_MAGIC,
            software_version: software_version.to_owned(),
            commit_hash: commit_hash.to_owned(),
            footer: KERNEL_HEADER_MAGIC,
        }
    }

    pub fn is_valid(&self) -> bool {
        self.header == KERNEL_HEADER_MAGIC && self.footer == KERNEL_HEADER_MAGIC
    }

    pub fn encode(&self) -> [u8; KERNEL_HEADER_SIZE] {
        let mut out = [0u8; KERNEL_HEADER_SIZE];
        put_word(&mut out, 0, self.header);
        put_text8(&mut out, 4, &self.software_version);
        put_text8(&mut out, 12, &self.commit_hash);
        put_word(&mut out, 20, self.footer);
        out
    }

    pub fn decode(bytes: &[u8; KERNEL_HEADER_SIZE]) -> Self {
        Self {
            header: word(bytes, 0),
            software_version: text8(bytes, 4),
            commit_hash: text8(bytes, 12),
            footer: word(bytes, 20),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_header_matches_the_bytes_of_the_official_firmware() {
        // Bytes read at 0x9000_0008 in firmware 26.4.0: f0 0d c0 de "26.4.0\0\0" "cc9262e\0" f0 0d c0 de.
        let expected: [u8; 24] = *b"\xf0\x0d\xc0\xde26.4.0\0\0cc9262e\0\xf0\x0d\xc0\xde";
        let header = KernelHeader::new("26.4.0", "cc9262e");
        assert_eq!(header.encode(), expected);
        assert_eq!(KernelHeader::decode(&expected), header);
        assert!(header.is_valid());
    }

    #[test]
    fn slot_header_matches_the_official_firmware() {
        // Security level 2, payload of 1,610,080 bytes.
        let header = SlotHeader {
            security_level: 2,
            payload_length: 1_610_080,
        };
        assert_eq!(header.encode(), [2, 0, 0, 0, 0x60, 0x91, 0x18, 0]);
        assert_eq!(SlotHeader::decode(&header.encode()), header);
    }
}
