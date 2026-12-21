//! Configuration errors and direct memory access errors.

use thiserror::Error;

/// What can fail when configuring memory or accessing it from the host.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MemoryError {
    /// A region must start and end on a page boundary (4 KiB) and must not be empty.
    #[error(
        "invalid region {name} (start {base:#x}, size {size:#x}): start and size must be multiples of 4 KiB, size must not be zero"
    )]
    BadRegion { name: String, base: u32, size: u32 },
    /// The region overlaps a region that is already declared.
    #[error("region {name} overlaps region {other}")]
    Overlap { name: String, other: String },
    /// An address (or part of the requested range) is not in any region.
    #[error("address {address:#010x} is outside every region")]
    Unmapped { address: u32 },
}
