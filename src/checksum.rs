//! CRC-32 checksum (IEEE 802.3 polynomial, as in zlib): summarizes the screen and the frames in the
//! test references. Encoding as an image (PNG...) is the host's job, not the core's.

/// CRC-32 (IEEE 802.3 polynomial, as in zlib).
pub fn crc32(data: &[u8]) -> u32 {
    crc32fast::hash(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_the_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }
}
