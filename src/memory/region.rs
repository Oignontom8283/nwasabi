//! Memory regions: public description and internal storage.

/// Size of a storage page: a region only allocates memory for the pages that are touched.
pub const PAGE_SIZE: u32 = 4096;
/// Size of a tracking line: access tracking is done in blocks of 32 bytes.
pub const LINE_SIZE: u32 = 32;

/// What the emulated program is allowed to do in a region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Perms {
    pub read: bool,
    pub write: bool,
    pub execute: bool,
}

impl Perms {
    /// Read and execute: flash as seen by the program.
    pub const READ_EXECUTE: Self = Self {
        read: true,
        write: false,
        execute: true,
    };
    /// Read only.
    pub const READ_ONLY: Self = Self {
        read: true,
        write: false,
        execute: false,
    };
    /// Read, write and execute: RAM.
    pub const READ_WRITE_EXECUTE: Self = Self {
        read: true,
        write: true,
        execute: true,
    };
    /// No access (memory reserved for the kernel).
    pub const NONE: Self = Self {
        read: false,
        write: false,
        execute: false,
    };
}

/// Kind of a region, for display and analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionKind {
    Flash,
    Ram,
    /// Memory that exists but that the program cannot touch (kernel).
    Reserved,
}

/// Description of a memory region to create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionSpec {
    pub name: String,
    pub base: u32,
    pub size: u32,
    pub perms: Perms,
    pub kind: RegionKind,
    /// Value of the bytes that were never written (0xFF for erased flash).
    pub fill: u8,
}

/// A region as seen from the outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionInfo {
    pub name: String,
    pub base: u32,
    pub size: u32,
    pub perms: Perms,
    pub kind: RegionKind,
}

/// Access flags per 32-byte line.
pub mod access {
    pub const READ: u8 = 1;
    pub const WRITE: u8 = 2;
    pub const EXECUTE: u8 = 4;
}

/// A range of addresses that has changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangedRange {
    pub start: u32,
    pub len: u32,
}

/// A memory page, and the copy of the allocated pages of a region (page index, contents).
pub type Page = Box<[u8; PAGE_SIZE as usize]>;
pub type SavedPages = Vec<(usize, Page)>;

/// Storage of a region: pages allocated on demand, access flags, write dates.
pub(super) struct Region {
    pub spec: RegionSpec,
    pages: Vec<Option<Box<[u8; PAGE_SIZE as usize]>>>,
    /// One byte per line: combination of [`access`].
    pub access: Vec<u8>,
    /// Date (write counter) of the last write of each line; created at the first write.
    pub stamps: Option<Vec<u64>>,
}

impl Region {
    pub fn new(spec: RegionSpec) -> Self {
        let pages = (spec.size / PAGE_SIZE) as usize;
        let lines = (spec.size / LINE_SIZE) as usize;
        Self {
            spec,
            pages: vec![None; pages],
            access: vec![0; lines],
            stamps: None,
        }
    }

    #[inline]
    pub fn contains(&self, address: u32, len: u32) -> bool {
        // Offset from the start of the region: an `address` smaller than `base` gives a large number and fails.
        let offset = address.wrapping_sub(self.spec.base);
        u64::from(offset) + u64::from(len) <= u64::from(self.spec.size)
    }

    /// Copies `out.len()` bytes from `offset` (already checked to be inside the region).
    pub fn copy_out(&self, offset: u32, out: &mut [u8]) {
        let mut done = 0usize;
        while done < out.len() {
            let at = offset as usize + done;
            let (page, inner) = (at / PAGE_SIZE as usize, at % PAGE_SIZE as usize);
            let n = (out.len() - done).min(PAGE_SIZE as usize - inner);
            match &self.pages[page] {
                Some(p) => out[done..done + n].copy_from_slice(&p[inner..inner + n]),
                None => out[done..done + n].fill(self.spec.fill),
            }
            done += n;
        }
    }

    /// Writes `data` from `offset` (already checked to be inside the region).
    pub fn copy_in(&mut self, offset: u32, data: &[u8]) {
        let fill = self.spec.fill;
        let mut done = 0usize;
        while done < data.len() {
            let at = offset as usize + done;
            let (page, inner) = (at / PAGE_SIZE as usize, at % PAGE_SIZE as usize);
            let n = (data.len() - done).min(PAGE_SIZE as usize - inner);
            let p = self.pages[page].get_or_insert_with(|| Box::new([fill; PAGE_SIZE as usize]));
            p[inner..inner + n].copy_from_slice(&data[done..done + n]);
            done += n;
        }
    }

    /// Reads `N` bytes (1 to 4) at `offset`: fast path when they are in the same page.
    #[inline]
    pub fn read_small<const N: usize>(&self, offset: u32) -> [u8; N] {
        let at = offset as usize;
        let (page, inner) = (at / PAGE_SIZE as usize, at % PAGE_SIZE as usize);
        if inner + N <= PAGE_SIZE as usize {
            return match &self.pages[page] {
                Some(p) => {
                    let mut out = [0u8; N];
                    out.copy_from_slice(&p[inner..inner + N]);
                    out
                }
                None => [self.spec.fill; N],
            };
        }
        let mut out = [0u8; N];
        self.copy_out(offset, &mut out);
        out
    }

    /// Writes `N` bytes (1 to 4) at `offset`: fast path when they are in the same page.
    #[inline]
    pub fn write_small<const N: usize>(&mut self, offset: u32, data: [u8; N]) {
        let at = offset as usize;
        let (page, inner) = (at / PAGE_SIZE as usize, at % PAGE_SIZE as usize);
        if inner + N <= PAGE_SIZE as usize {
            let fill = self.spec.fill;
            let p = self.pages[page].get_or_insert_with(|| Box::new([fill; PAGE_SIZE as usize]));
            p[inner..inner + N].copy_from_slice(&data);
        } else {
            self.copy_in(offset, &data);
        }
    }

    /// Like `mark_access` for an access of 1 to 4 bytes (at most two lines).
    #[inline]
    pub fn mark_small(&mut self, offset: u32, len: u32, flag: u8) {
        let first = (offset / LINE_SIZE) as usize;
        let last = ((offset + len - 1) / LINE_SIZE) as usize;
        self.access[first] |= flag;
        if last != first {
            self.access[last] |= flag;
        }
    }

    /// Like `stamp` for an access of 1 to 4 bytes.
    #[inline]
    pub fn stamp_small(&mut self, offset: u32, len: u32, tick: u64) {
        let lines = (self.spec.size / LINE_SIZE) as usize;
        let stamps = self.stamps.get_or_insert_with(|| vec![0; lines]);
        let first = (offset / LINE_SIZE) as usize;
        let last = ((offset + len - 1) / LINE_SIZE) as usize;
        stamps[first] = tick;
        stamps[last] = tick;
    }

    /// Marks the lines touched by `[offset, offset + len)` with the flag `flag`.
    pub fn mark_access(&mut self, offset: u32, len: u32, flag: u8) {
        for line in &mut self.access[line_range(offset, len)] {
            *line |= flag;
        }
    }

    /// True if any of the lines of `[offset, offset + len)` carries the flag `flag`.
    pub fn has_access(&self, offset: u32, len: u32, flag: u8) -> bool {
        self.access[line_range(offset, len)]
            .iter()
            .any(|line| line & flag != 0)
    }

    /// Dates the write of the lines touched by `[offset, offset + len)`.
    pub fn stamp(&mut self, offset: u32, len: u32, tick: u64) {
        let lines = (self.spec.size / LINE_SIZE) as usize;
        let stamps = self.stamps.get_or_insert_with(|| vec![0; lines]);
        stamps[line_range(offset, len)].fill(tick);
    }

    /// Copy of the allocated pages (page index, contents).
    pub fn snapshot_pages(&self) -> SavedPages {
        self.pages
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.as_ref().map(|p| (i, p.clone())))
            .collect()
    }

    /// Puts the pages back in the state of a copy: those that are not in it become blank again.
    pub fn restore_pages(&mut self, saved: &[(usize, Page)]) {
        self.pages.fill(None);
        for (i, data) in saved {
            self.pages[*i] = Some(data.clone());
        }
    }

    /// Start addresses of the pages actually allocated.
    pub fn allocated_page_addresses(&self) -> Vec<u32> {
        (0..self.pages.len())
            .filter(|&i| self.pages[i].is_some())
            .map(|i| self.spec.base + i as u32 * PAGE_SIZE)
            .collect()
    }

    /// Number of pages actually allocated.
    pub fn allocated_pages(&self) -> usize {
        self.pages.iter().filter(|p| p.is_some()).count()
    }
}

/// Indices of the 32-byte lines touched by `[offset, offset + len)`.
fn line_range(offset: u32, len: u32) -> std::ops::Range<usize> {
    let first = (offset / LINE_SIZE) as usize;
    let last = ((offset + len.max(1) - 1) / LINE_SIZE) as usize;
    first..last + 1
}
