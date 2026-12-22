//! Cache of decoded instructions.
//!
//! Decoding an instruction costs more than executing it: most of the time, a program
//! loops over the same instructions. The cache keeps, for an address, the decoded
//! instruction and its size. It is "direct mapped": an address maps to a single slot.
//!
//! The memory contents can change (code copied to RAM, flash reprogrammed by the host); the
//! bus then says that its "code epoch" has changed (`Bus::code_epoch`) and the whole cache is
//! cleared. A bus that cannot track its modifications answers `None`: the cache is disabled.

use super::instr::Instr;

/// Number of slots (power of two). An instruction takes 2 or 4 bytes: 4096 slots
/// cover 8 KiB of code without conflict.
const SLOTS: usize = 4096;

#[derive(Clone, Copy)]
struct Entry {
    address: u32,
    size: u8,
    instr: Instr,
}

const EMPTY: Entry = Entry {
    address: u32::MAX,
    size: 0,
    instr: Instr::Nop,
};

#[derive(Clone, Default)]
pub(super) struct DecodeCache {
    entries: Vec<Entry>,
    epoch: Option<u64>,
}

impl std::fmt::Debug for DecodeCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DecodeCache {{ epoch: {:?} }}", self.epoch)
    }
}

impl DecodeCache {
    fn slot(address: u32) -> usize {
        (address >> 1) as usize & (SLOTS - 1)
    }

    /// Takes into account the code epoch announced by the bus; clears the cache if it changed.
    #[inline]
    fn sync(&mut self, epoch: Option<u64>) {
        if self.epoch != epoch || self.entries.is_empty() {
            self.entries.clear();
            if epoch.is_some() {
                self.entries.resize(SLOTS, EMPTY);
            }
            self.epoch = epoch;
        }
    }

    /// The decoded instruction at `address` and its size, if it is cached.
    #[inline]
    pub fn lookup(&mut self, address: u32, epoch: Option<u64>) -> Option<(Instr, u8)> {
        self.sync(epoch);
        let entry = self.entries.get(Self::slot(address))?;
        (entry.address == address).then_some((entry.instr, entry.size))
    }

    #[inline]
    pub fn insert(&mut self, address: u32, size: u8, instr: Instr) {
        if let Some(entry) = self.entries.get_mut(Self::slot(address)) {
            *entry = Entry {
                address,
                size,
                instr,
            };
        }
    }
}
