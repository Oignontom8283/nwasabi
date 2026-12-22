/// Size of a memory access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    U8,
    U16,
    U32,
}

/// Why a memory access failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultKind {
    /// No memory at this address.
    Unmapped,
    /// The memory exists but the access (read, write or execute) is not allowed.
    AccessDenied,
    /// Exclusive access (`ldrex`, `strex`...) refused: the memory is shareable and the bus has no
    /// global exclusive monitor, as on the calculator (see [`Bus::check_exclusive`]).
    ExclusiveUnsupported,
}

/// A failed memory access, reported by a [`Bus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusFault {
    pub address: u32,
    pub write: bool,
    pub width: Width,
    pub kind: FaultKind,
}

/// The memory that the processor reads and writes.
///
/// All methods take `&mut self` because an access can have side effects
/// (hardware register, access tracking...). Values are little-endian.
pub trait Bus {
    fn read8(&mut self, address: u32) -> Result<u8, BusFault>;
    fn read16(&mut self, address: u32) -> Result<u16, BusFault>;
    fn read32(&mut self, address: u32) -> Result<u32, BusFault>;
    fn write8(&mut self, address: u32, value: u8) -> Result<(), BusFault>;
    fn write16(&mut self, address: u32, value: u16) -> Result<(), BusFault>;
    fn write32(&mut self, address: u32, value: u32) -> Result<(), BusFault>;

    /// Checks an exclusive access (`ldrex`, `ldrexb`, `ldrexh`, `strex`, `strexb`, `strexh`) before it
    /// happens. A bus can refuse it with [`FaultKind::ExclusiveUnsupported`]: this is what the
    /// hardware does when the target memory is "shareable" and the system has no global exclusive
    /// monitor. By default everything is allowed.
    fn check_exclusive(
        &mut self,
        _address: u32,
        _write: bool,
        _width: Width,
    ) -> Result<(), BusFault> {
        Ok(())
    }

    /// Number that changes each time code that has already run may have been modified. The processor
    /// uses it to keep decoded instructions: as long as it does not change, they are
    /// still valid. `None` (default): the bus does not track it, nothing is kept.
    fn code_epoch(&self) -> Option<u64> {
        None
    }

    /// Reads `out.len()` consecutive bytes (program access). Byte by byte by default; a bus
    /// can do it in a single block, which speeds up pixel and text transfers.
    fn read_block(&mut self, address: u32, out: &mut [u8]) -> Result<(), BusFault> {
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = self.read8(address.wrapping_add(i as u32))?;
        }
        Ok(())
    }

    /// Writes consecutive bytes (program access).
    fn write_block(&mut self, address: u32, data: &[u8]) -> Result<(), BusFault> {
        for (i, &byte) in data.iter().enumerate() {
            self.write8(address.wrapping_add(i as u32), byte)?;
        }
        Ok(())
    }

    /// Write by the simulated kernel (flash programming), allowed even in a read-only
    /// area. Returns false if the addresses are not all mapped. Not supported by default.
    fn privileged_write(&mut self, _address: u32, _data: &[u8]) -> bool {
        false
    }

    /// Reads an instruction halfword. By default this is a plain 16-bit read; a bus can
    /// override it to tell instruction fetch apart from data reads.
    fn fetch16(&mut self, address: u32) -> Result<u16, BusFault> {
        self.read16(address)
    }
}
