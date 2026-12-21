//! Watchpoints: report (and if needed interrupt) the program's accesses to a range.

use std::collections::VecDeque;

/// Which accesses trigger a watchpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchKind {
    Read,
    Write,
    ReadWrite,
}

impl WatchKind {
    fn matches(self, write: bool) -> bool {
        match self {
            Self::Read => !write,
            Self::Write => write,
            Self::ReadWrite => true,
        }
    }
}

/// Identifier of a watchpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchId(pub u32);

/// An access that triggered a watchpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchHit {
    pub id: WatchId,
    pub address: u32,
    /// Width of the access in bytes (1, 2 or 4).
    pub width: u8,
    pub write: bool,
    /// Value written, or value read.
    pub value: u32,
    /// Address of the instruction that made the access (known as long as a watchpoint exists).
    pub pc: u32,
}

#[derive(Debug, Clone)]
struct Watch {
    id: WatchId,
    start: u32,
    end: u64,
    kind: WatchKind,
    /// Interrupt execution at the first access.
    stop: bool,
}

/// Maximum number of triggers kept waiting to be read by the host.
const MAX_HITS: usize = 4096;

/// The watchpoints of a memory.
#[derive(Debug, Clone, Default)]
pub(super) struct Watchpoints {
    watches: Vec<Watch>,
    next_id: u32,
    hits: VecDeque<WatchHit>,
    /// Triggers lost for lack of room.
    pub dropped: u64,
    stop_hit: Option<WatchHit>,
    pc: u32,
    /// Watchpoints are ignored (during a history replay) without being removed.
    suspended: bool,
}

impl Watchpoints {
    pub fn is_empty(&self) -> bool {
        self.watches.is_empty() || self.suspended
    }

    pub fn set_suspended(&mut self, suspended: bool) {
        self.suspended = suspended;
        self.hits.clear();
        self.stop_hit = None;
    }

    pub fn add(&mut self, start: u32, len: u32, kind: WatchKind, stop: bool) -> WatchId {
        let id = WatchId(self.next_id);
        self.next_id += 1;
        self.watches.push(Watch {
            id,
            start,
            end: u64::from(start) + u64::from(len),
            kind,
            stop,
        });
        id
    }

    pub fn remove(&mut self, id: WatchId) -> bool {
        let before = self.watches.len();
        self.watches.retain(|w| w.id != id);
        self.watches.len() != before
    }

    pub fn set_pc(&mut self, pc: u32) {
        self.pc = pc;
    }

    pub fn list(&self) -> Vec<(WatchId, u32, u32, WatchKind, bool)> {
        self.watches
            .iter()
            .map(|w| {
                (
                    w.id,
                    w.start,
                    (w.end - u64::from(w.start)) as u32,
                    w.kind,
                    w.stop,
                )
            })
            .collect()
    }

    pub fn has_stopping(&self) -> bool {
        !self.suspended && self.watches.iter().any(|w| w.stop)
    }

    /// Records an access by the program.
    pub fn check(&mut self, address: u32, width: u8, write: bool, value: u32) {
        let end = u64::from(address) + u64::from(width);
        for w in &self.watches {
            if !w.kind.matches(write) || u64::from(address) >= w.end || end <= u64::from(w.start) {
                continue;
            }
            let hit = WatchHit {
                id: w.id,
                address,
                width,
                write,
                value,
                pc: self.pc,
            };
            if self.hits.len() == MAX_HITS {
                self.hits.pop_front();
                self.dropped += 1;
            }
            self.hits.push_back(hit);
            if w.stop && self.stop_hit.is_none() {
                self.stop_hit = Some(hit);
            }
        }
    }

    pub fn take_hits(&mut self) -> Vec<WatchHit> {
        self.hits.drain(..).collect()
    }

    pub fn take_stop(&mut self) -> Option<WatchHit> {
        self.stop_hit.take()
    }
}
