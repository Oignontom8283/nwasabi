//! Emulated memory: flash and RAM regions with access permissions, lazy allocation and tracking
//! of what the program reads, writes and executes.
//!
//! [`Memory`] implements the `cpu::Bus` trait: it is what the processor sees. The host, for its part,
//! has "direct" accesses (`read_bytes`, `write_bytes`...) that ignore permissions: they
//! are used to build the device image and to inspect memory, and do not count as
//! activity of the program (they do not mark lines as read or written by it).

mod bus;
mod error;
mod region;
mod watch;

pub use error::MemoryError;
pub use region::{
    ChangedRange, LINE_SIZE, PAGE_SIZE, Perms, RegionInfo, RegionKind, RegionSpec, access,
};
pub use watch::{WatchHit, WatchId, WatchKind};

use region::Region;

/// A copy of the contents of the regions that change during execution (RAM, simulated registers: everything except flash), to go back to it
/// later (see [`Memory::snapshot_volatile`]).
#[derive(Clone)]
pub struct VolatileImage {
    regions: Vec<(usize, region::SavedPages)>,
}

impl VolatileImage {
    /// Bytes copied (to bound the memory taken by a history).
    pub fn bytes(&self) -> usize {
        self.regions
            .iter()
            .map(|(_, pages)| pages.len() * PAGE_SIZE as usize)
            .sum()
    }
}

/// The address space of the emulated device.
pub struct Memory {
    regions: Vec<Region>,
    /// Indices of the last two regions used: a program mostly alternates between two regions (its stack or heap
    /// in RAM, its constants in flash), and the most recent one is tried first.
    last: usize,
    previous: usize,
    /// Counter incremented at each write; used to date modifications.
    tick: u64,
    watches: watch::Watchpoints,
    /// Changes when code that has already been executed may have been modified (see `Bus::code_epoch`).
    code_epoch: u64,
    /// Accepts exclusive accesses (`ldrex`, `strex`) in RAM. False by default, as on the
    /// calculator (see [`Memory::allow_exclusive_accesses`]).
    exclusive_accesses: bool,
}

impl Default for Memory {
    fn default() -> Self {
        Self::new()
    }
}

impl Memory {
    pub fn new() -> Self {
        Self {
            regions: Vec::new(),
            last: 0,
            previous: 0,
            tick: 0,
            watches: watch::Watchpoints::default(),
            code_epoch: 0,
            exclusive_accesses: false,
        }
    }

    /// Chooses whether exclusive accesses (`ldrex*`, `strex*`) are allowed in RAM.
    ///
    /// On the calculator, the MPU declares all of SRAM "shareable" and the bus has no global
    /// exclusive monitor: these instructions cause a BusFault there. That is the default
    /// behavior here (flash, which is not shareable, accepts them). The processor tests against
    /// QEMU, which has no such limit, allow them.
    pub fn allow_exclusive_accesses(&mut self, allow: bool) {
        self.exclusive_accesses = allow;
    }

    /// Adds a region. It must not overlap any existing region.
    pub fn add_region(&mut self, spec: RegionSpec) -> Result<(), MemoryError> {
        let bad = spec.size == 0
            || !spec.base.is_multiple_of(PAGE_SIZE)
            || !spec.size.is_multiple_of(PAGE_SIZE)
            || u64::from(spec.base) + u64::from(spec.size) > 1 << 32;
        if bad {
            return Err(MemoryError::BadRegion {
                name: spec.name,
                base: spec.base,
                size: spec.size,
            });
        }
        let end = u64::from(spec.base) + u64::from(spec.size);
        if let Some(other) = self.regions.iter().find(|r| {
            u64::from(r.spec.base) < end
                && u64::from(spec.base) < u64::from(r.spec.base) + u64::from(r.spec.size)
        }) {
            return Err(MemoryError::Overlap {
                name: spec.name,
                other: other.spec.name.clone(),
            });
        }
        self.regions.push(Region::new(spec));
        Ok(())
    }

    /// The declared regions, in creation order.
    pub fn regions(&self) -> Vec<RegionInfo> {
        self.regions
            .iter()
            .map(|r| RegionInfo {
                name: r.spec.name.clone(),
                base: r.spec.base,
                size: r.spec.size,
                perms: r.spec.perms,
                kind: r.spec.kind,
            })
            .collect()
    }

    /// Index of the region that contains `[address, address + len)`, if it exists.
    fn find(&mut self, address: u32, len: u32) -> Option<usize> {
        if self
            .regions
            .get(self.last)
            .is_some_and(|r| r.contains(address, len))
        {
            return Some(self.last);
        }
        if self
            .regions
            .get(self.previous)
            .is_some_and(|r| r.contains(address, len))
        {
            std::mem::swap(&mut self.last, &mut self.previous);
            return Some(self.last);
        }
        let found = self.regions.iter().position(|r| r.contains(address, len))?;
        self.previous = self.last;
        self.last = found;
        Some(found)
    }

    /// True if `address` is in a region.
    pub fn is_mapped(&mut self, address: u32) -> bool {
        self.find(address, 1).is_some()
    }

    // ---- direct host accesses (ignore permissions) ------------------------------------------

    /// Reads `out.len()` bytes without going through access permissions and without counting as a read
    /// by the program.
    pub fn read_into(&mut self, address: u32, out: &mut [u8]) -> Result<(), MemoryError> {
        let len = out.len() as u32;
        let index = self
            .find(address, len)
            .ok_or(MemoryError::Unmapped { address })?;
        let region = &self.regions[index];
        region.copy_out(address - region.spec.base, out);
        Ok(())
    }

    /// Reads `len` bytes (host access).
    pub fn read_bytes(&mut self, address: u32, len: u32) -> Result<Vec<u8>, MemoryError> {
        let mut out = vec![0; len as usize];
        self.read_into(address, &mut out)?;
        Ok(out)
    }

    /// Reads a 32-bit little-endian word (host access).
    pub fn read_u32(&mut self, address: u32) -> Result<u32, MemoryError> {
        let mut b = [0u8; 4];
        self.read_into(address, &mut b)?;
        Ok(u32::from_le_bytes(b))
    }

    /// Writes bytes, even in a read-only region (host access, for example to
    /// "flash" an app). The modification is dated: see [`Memory::changes_since`].
    pub fn write_bytes(&mut self, address: u32, data: &[u8]) -> Result<(), MemoryError> {
        let index = self
            .find(address, data.len() as u32)
            .ok_or(MemoryError::Unmapped { address })?;
        self.tick += 1;
        let tick = self.tick;
        let region = &mut self.regions[index];
        let offset = address - region.spec.base;
        if region.has_access(offset, data.len() as u32, access::EXECUTE) {
            self.code_epoch += 1;
        }
        let region = &mut self.regions[index];
        region.copy_in(offset, data);
        region.stamp(offset, data.len() as u32, tick);
        Ok(())
    }

    /// Writes a 32-bit little-endian word (host access).
    pub fn write_u32(&mut self, address: u32, value: u32) -> Result<(), MemoryError> {
        self.write_bytes(address, &value.to_le_bytes())
    }

    /// Fills `[address, address + len)` with `value` (host access).
    pub fn fill(&mut self, address: u32, len: u32, value: u8) -> Result<(), MemoryError> {
        self.write_bytes(address, &vec![value; len as usize])
    }

    // ---- tracking -----------------------------------------------------------------------------

    /// Access flags of region `name`, one byte per 32-byte line
    /// (combination of [`access::READ`], [`access::WRITE`], [`access::EXECUTE`]).
    pub fn access_map(&self, name: &str) -> Option<&[u8]> {
        self.regions
            .iter()
            .find(|r| r.spec.name == name)
            .map(|r| r.access.as_slice())
    }

    /// Replaces the access flags of region `name` (restoring a saved state). Returns false if the
    /// region does not exist or if the size does not match.
    pub fn set_access_map(&mut self, name: &str, map: &[u8]) -> bool {
        self.code_epoch += 1;
        match self.regions.iter_mut().find(|r| r.spec.name == name) {
            Some(r) if r.access.len() == map.len() => {
                r.access.copy_from_slice(map);
                true
            }
            _ => false,
        }
    }

    /// Start addresses of all allocated pages (the others hold the fill byte
    /// of their region everywhere), in region order then address order.
    pub fn allocated_page_addresses(&self) -> Vec<u32> {
        self.regions
            .iter()
            .flat_map(|r| r.allocated_page_addresses())
            .collect()
    }

    /// Clears all access flags (for example when an app starts).
    pub fn clear_access(&mut self) {
        // Lines no longer carry "executed": changes to the code would no longer be seen.
        self.code_epoch += 1;
        for r in &mut self.regions {
            r.access.fill(0);
        }
    }

    /// Copies the contents of all regions that are not flash.
    pub fn snapshot_volatile(&self) -> VolatileImage {
        VolatileImage {
            regions: self
                .regions
                .iter()
                .enumerate()
                .filter(|(_, r)| r.spec.kind != RegionKind::Flash)
                .map(|(i, r)| (i, r.snapshot_pages()))
                .collect(),
        }
    }

    /// Puts these regions back in the state of the copy. Access flags are not touched; already decoded code is
    /// invalidated (executable RAM may have changed).
    pub fn restore_volatile(&mut self, image: &VolatileImage) {
        for (index, pages) in &image.regions {
            if let Some(region) = self.regions.get_mut(*index) {
                region.restore_pages(pages);
            }
        }
        self.tick += 1;
        self.code_epoch += 1;
    }

    /// Has any flash content changed since `cursor`? (A copy of the volatile regions does not undo it.)
    pub fn flash_changed_since(&self, cursor: u64) -> bool {
        self.regions.iter().any(|r| {
            r.spec.kind == RegionKind::Flash
                && r.stamps
                    .as_ref()
                    .is_some_and(|s| s.iter().any(|&t| t > cursor))
        })
    }

    /// Current value of the modification counter; to be passed later to [`Memory::changes_since`].
    pub fn change_cursor(&self) -> u64 {
        self.tick
    }

    /// Ranges modified (by the program or by the host) since `cursor`, merged per region and
    /// sorted by address. The granularity is the 32-byte line.
    pub fn changes_since(&self, cursor: u64) -> Vec<ChangedRange> {
        let mut ranges: Vec<ChangedRange> = Vec::new();
        let mut order: Vec<&Region> = self.regions.iter().collect();
        order.sort_by_key(|r| r.spec.base);
        for region in order {
            let Some(stamps) = &region.stamps else {
                continue;
            };
            let mut open: Option<(usize, usize)> = None;
            for (line, &stamp) in stamps.iter().enumerate() {
                match (stamp > cursor, open) {
                    (true, Some((start, _))) => open = Some((start, line)),
                    (true, None) => open = Some((line, line)),
                    (false, Some((start, end))) => {
                        ranges.push(line_span(region.spec.base, start, end));
                        open = None;
                    }
                    (false, None) => {}
                }
            }
            if let Some((start, end)) = open {
                ranges.push(line_span(region.spec.base, start, end));
            }
        }
        ranges
    }

    /// Watches the program's accesses to `[start, start + len)`. Host accesses do not
    /// count. With `stop`, the emulator stops at the first access (see `Emulator::run`).
    pub fn watch(&mut self, start: u32, len: u32, kind: WatchKind, stop: bool) -> WatchId {
        self.watches.add(start, len, kind, stop)
    }

    /// Removes a watchpoint; false if it did not exist.
    pub fn unwatch(&mut self, id: WatchId) -> bool {
        self.watches.remove(id)
    }

    /// Ignores (or resumes) watchpoints without removing them; pending accesses are forgotten.
    pub fn suspend_watches(&mut self, suspended: bool) {
        self.watches.set_suspended(suspended);
    }

    /// The watchpoints set: ID, start, length, kind and stop.
    pub fn watch_list(&self) -> Vec<(WatchId, u32, u32, WatchKind, bool)> {
        self.watches.list()
    }

    /// The accesses observed since the last call (the oldest are lost beyond 4096).
    pub fn take_watch_hits(&mut self) -> Vec<WatchHit> {
        self.watches.take_hits()
    }

    /// First access to a watchpoint "with stop", if there has been one.
    pub fn take_watch_stop(&mut self) -> Option<WatchHit> {
        self.watches.take_stop()
    }

    /// Tells memory the current instruction, so that observed accesses carry it.
    pub fn set_watch_pc(&mut self, pc: u32) {
        self.watches.set_pc(pc);
    }

    /// True if a watchpoint exists, with or without stop.
    pub fn is_watching(&self) -> bool {
        !self.watches.is_empty()
    }

    /// True if a watchpoint exists that interrupts execution.
    pub fn has_stopping_watch(&self) -> bool {
        self.watches.has_stopping()
    }

    /// Lowest and highest addresses of the lines of `[start, end)` that carry the flag
    /// `flag` (see [`access`]): measures the extent of a region actually used.
    pub fn access_extent(&self, start: u32, end: u32, flag: u8) -> Option<(u32, u32)> {
        let region = self.regions.iter().find(|r| r.contains(start, 1))?;
        let base = region.spec.base;
        let first = ((start - base) / LINE_SIZE) as usize;
        let last = ((end.min(base + region.spec.size) - base).div_ceil(LINE_SIZE)) as usize;
        let lines = region.access.get(first..last)?;
        let low = lines.iter().position(|&a| a & flag != 0)?;
        let high = lines.iter().rposition(|&a| a & flag != 0)?;
        Some((
            base + (first + low) as u32 * LINE_SIZE,
            base + (first + high + 1) as u32 * LINE_SIZE,
        ))
    }

    /// Number of 4 KiB pages actually allocated in region `name` (real consumption).
    pub fn allocated_pages(&self, name: &str) -> Option<usize> {
        self.regions
            .iter()
            .find(|r| r.spec.name == name)
            .map(Region::allocated_pages)
    }
}

fn line_span(base: u32, first: usize, last: usize) -> ChangedRange {
    let start = base + first as u32 * LINE_SIZE;
    ChangedRange {
        start,
        len: (last - first + 1) as u32 * LINE_SIZE,
    }
}

#[cfg(test)]
mod tests;
