//! Debugging by going back in time: since emulation is deterministic, we keep regular restore points (processor, kernel,
//! RAM) and the log of the keys and time passes given by the host; going back means restoring the
//! previous restore point and then replaying, instruction by instruction, up to the wanted place.
//!
//! While a history is running, any command that modifies the device other than through execution, keys or time
//! (writing memory, changing a register, loading...) resets it to zero: what was not recorded cannot be replayed.

use std::collections::VecDeque;

use crate::cpu::Cpu;
use crate::emulator::{Emulator, RunStop};
use crate::json::{Value, ValueExt};
use crate::kernel::Kernel;
use crate::memory::VolatileImage;

use super::{Reply, Session, views};

/// Instructions between two restore points, and number of points kept: the history covers `interval × capacity` instructions.
const DEFAULT_INTERVAL: u64 = 250_000;
const DEFAULT_CAPACITY: usize = 100;
/// At most this number of replay rounds without progress before giving up (avoids going in circles).
const STALL_LIMIT: u32 = 100_000;

struct Checkpoint {
    cycles: u64,
    cpu: Cpu,
    kernel: Kernel,
    memory: VolatileImage,
    frames: u64,
}

/// A host command that changes the course of execution: key or time pass, to replay.
struct Input {
    cycles: u64,
    request: Value,
}

pub struct History {
    interval: u64,
    capacity: usize,
    checkpoints: VecDeque<Checkpoint>,
    inputs: Vec<Input>,
    /// Counter of memory modifications at the last flash check.
    flash_cursor: u64,
}

/// What a command does to the history.
pub enum Effect {
    /// Nothing: read, breakpoint...
    None,
    /// To record for replay (key, time).
    Input,
    /// Makes execution advance (handled by `run` and `step` themselves).
    Forward,
    /// Modifies the device without being replayable: the history restarts from zero.
    Reset,
}

/// Classifies a command by its effect on the history.
pub fn effect_of(cmd: &str) -> Effect {
    match cmd {
        "key" | "advance" => Effect::Input,
        "run" | "step" | "step_source" | "step_back" | "reverse_continue" | "history_goto" => {
            Effect::Forward
        }
        "cpu" | "regions" | "usage" | "memory_read" | "changes" | "watch" | "unwatch"
        | "watch_list" | "watch_hits" | "svc_stats" | "svc_log" | "time" | "screen" | "inspect"
        | "disasm" | "symbol" | "symbols" | "backtrace" | "profile" | "break" | "unbreak"
        | "breaks" | "fs_list" | "fs_stats" | "fs_read" | "fs_export" | "settings_get" | "dump"
        | "help" | "history" | "stdout" | "flash_export" => Effect::None,
        // Source code debugging: reads, or expressions that signal themselves that they modified the device
        // (assignment, function call) and then reset the history to zero.
        "debug_info" | "line_at" | "source_lines" | "break_line" | "unbreak_line"
        | "break_function" | "frames" | "locals" | "globals" | "eval" | "assign" | "ptype"
        | "export_elf" => Effect::None,
        _ => Effect::Reset,
    }
}

impl History {
    fn new(interval: u64, capacity: usize, emu: &Emulator) -> Self {
        Self {
            interval: interval.max(1_000),
            capacity: capacity.clamp(2, 2_000),
            checkpoints: VecDeque::new(),
            inputs: Vec::new(),
            flash_cursor: emu.device.memory.change_cursor(),
        }
    }

    fn take(&mut self, emu: &Emulator, frames: u64) {
        // Flash that changes (files written by the application) cannot be restored: what precedes is no longer replayable.
        if emu.device.memory.flash_changed_since(self.flash_cursor) {
            self.checkpoints.clear();
            self.inputs.clear();
        }
        self.flash_cursor = emu.device.memory.change_cursor();
        self.checkpoints.push_back(Checkpoint {
            cycles: emu.cpu.cycles,
            cpu: emu.cpu.clone(),
            kernel: emu.kernel.clone(),
            memory: emu.device.memory.snapshot_volatile(),
            frames,
        });
        while self.checkpoints.len() > self.capacity {
            self.checkpoints.pop_front();
            // The keys from before the oldest restore point are no longer needed.
            let oldest = self.checkpoints.front().map_or(0, |c| c.cycles);
            self.inputs.retain(|i| i.cycles >= oldest);
        }
    }

    /// Is a new restore point needed?
    pub fn due(&self, cycles: u64) -> bool {
        self.checkpoints
            .back()
            .is_none_or(|c| cycles >= c.cycles + self.interval)
    }

    pub fn interval(&self) -> u64 {
        self.interval
    }
}

impl Session {
    /// Takes a restore point if the history is running and it is time.
    pub(super) fn history_tick(&mut self) {
        let frames = self.frames;
        if let (Some(history), Some(emu)) = (self.history.as_mut(), self.emu.as_ref())
            && history.due(emu.cpu.cycles)
        {
            history.take(emu, frames);
        }
    }

    /// Instructions not to exceed for the next execution slice (so as not to miss the time of a restore point).
    pub(super) fn history_slice(&self) -> Option<u64> {
        self.history.as_ref().map(History::interval)
    }

    /// Records a key or a time pass of the host, to be able to replay it.
    pub(super) fn history_record(&mut self, request: &Value) {
        self.history_fork();
        if let (Some(history), Some(emu)) = (self.history.as_mut(), self.emu.as_ref()) {
            history.inputs.push(Input {
                cycles: emu.cpu.cycles,
                request: request.clone(),
            });
        }
    }

    /// The device was just modified otherwise: the history restarts from zero (if it is running).
    pub(super) fn history_reset(&mut self) {
        let frames = self.frames;
        if let (Some(history), Some(emu)) = (self.history.as_mut(), self.emu.as_ref()) {
            history.checkpoints.clear();
            history.inputs.clear();
            history.take(emu, frames);
        }
    }

    /// Restores the most recent restore point at `target` instructions or before, without touching the recorded keys.
    fn restore_before(&mut self, target: u64) -> Result<u64, String> {
        let history = self
            .history
            .as_ref()
            .ok_or("the history is not started (history start)")?;
        let checkpoint = history
            .checkpoints
            .iter()
            .rev()
            .find(|c| c.cycles <= target)
            .ok_or("no history that far back: the oldest restore point is more recent")?;
        let (cpu, kernel, memory, frames, cycles) = (
            checkpoint.cpu.clone(),
            checkpoint.kernel.clone(),
            checkpoint.memory.clone(),
            checkpoint.frames,
            checkpoint.cycles,
        );
        let emu = self.emu.as_mut().ok_or("no device")?;
        emu.cpu = cpu;
        emu.kernel = kernel;
        emu.device.memory.restore_volatile(&memory);
        self.frames = frames;
        Ok(cycles)
    }

    /// Replays from the current state up to `target` instructions (host keys and time included). Breakpoints and
    /// watchpoints are ignored; if `scan` is given, it receives every stop they would have caused (instructions, kind).
    fn replay_to(
        &mut self,
        target: u64,
        mut scan: Option<&mut Vec<(u64, Value)>>,
    ) -> Result<(), String> {
        let mut applied = 0usize;
        {
            let history = self.history.as_ref().ok_or("the history is not started")?;
            let now = self.emu.as_ref().ok_or("no device")?.cpu.cycles;
            // The entries from before the restore point are already in its state.
            applied = applied.max(history.inputs.iter().take_while(|i| i.cycles < now).count());
        }
        let mut stalls = 0u32;
        loop {
            let now = self.emu.as_ref().ok_or("no device")?.cpu.cycles;
            // The entries due now.
            loop {
                let due = {
                    let history = self.history.as_ref().ok_or("the history is not started")?;
                    history
                        .inputs
                        .get(applied)
                        .filter(|i| i.cycles <= now)
                        .map(|i| i.request.clone())
                };
                let Some(request) = due else { break };
                self.replay_input(&request)?;
                applied += 1;
                stalls = 0;
            }
            if now >= target {
                return Ok(());
            }
            let limit = {
                let history = self.history.as_ref().ok_or("the history is not started")?;
                history
                    .inputs
                    .get(applied)
                    .map_or(target, |i| i.cycles.min(target))
            };
            let emu = self.emu.as_mut().ok_or("no device")?;
            let stop = emu.run((limit - now).max(1));
            let moved = emu.cpu.cycles != now;
            match &stop {
                RunStop::Budget | RunStop::Frame | RunStop::Sleep { .. } => {}
                RunStop::Breakpoint { .. } | RunStop::Watchpoint(_) => {
                    if let Some(list) = scan.as_deref_mut() {
                        list.push((emu.cpu.cycles, views::stop(&stop)));
                    }
                }
                // An event wait only advances if the host did something at that moment: otherwise, the replay is over.
                RunStop::WaitEvent { .. } => {
                    let pending = self.history.as_ref().is_some_and(|h| {
                        h.inputs.get(applied).is_some_and(|i| {
                            i.cycles <= self.emu.as_ref().map_or(0, |e| e.cpu.cycles)
                        })
                    });
                    if !pending && !moved {
                        return Ok(());
                    }
                }
                _ => return Ok(()),
            }
            stalls = if moved { 0 } else { stalls + 1 };
            if stalls > STALL_LIMIT {
                return Err("the replay is no longer progressing".to_owned());
            }
        }
    }

    fn replay_input(&mut self, request: &Value) -> Result<(), String> {
        let cmd = request.get("cmd").and_then(Value::as_str).unwrap_or("");
        match cmd {
            "key" => self.key(request).map(|_| ()),
            "advance" => {
                let us = match request.get("us") {
                    Some(_) => u64::from(super::number(request, "us")?),
                    None => u64::from(super::number(request, "ms")?) * 1000,
                };
                self.emu
                    .as_mut()
                    .ok_or("no device")?
                    .kernel
                    .advance_time(us);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Before executing forward from a moment that was gone back to: what was recorded afterwards will no longer happen (other path).
    pub(super) fn history_fork(&mut self) {
        let now = self.emu.as_ref().map_or(0, |e| e.cpu.cycles);
        if let Some(history) = self.history.as_mut() {
            history.checkpoints.retain(|c| c.cycles <= now);
            history.inputs.retain(|i| i.cycles <= now);
        }
    }

    fn history_to(&mut self, target: u64) -> Result<(), String> {
        self.restore_before(target)?;
        self.emu
            .as_mut()
            .ok_or("no device")?
            .suspend_debugging(true);
        let outcome = self.replay_to(target, None);
        let emu = self.emu.as_mut().ok_or("no device")?;
        emu.suspend_debugging(false);
        outcome
    }

    fn position(&mut self) -> Result<Value, String> {
        let emu = self.emu()?;
        Ok(Value::object()
            .with("cycles", emu.cpu.cycles)
            .with("time_ms", emu.time_us() / 1000))
    }

    /// The `history` command: start, stop, or read the history state.
    pub(super) fn history_command(&mut self, req: &Value) -> Reply {
        let action = req
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("status");
        match action {
            "start" => {
                let interval = req
                    .get("interval")
                    .and_then(Value::as_u32)
                    .map_or(DEFAULT_INTERVAL, u64::from);
                let capacity = req
                    .get("capacity")
                    .and_then(Value::as_u32)
                    .map_or(DEFAULT_CAPACITY, |n| n as usize);
                let frames = self.frames;
                let emu = self.emu.as_ref().ok_or("no device: use `new` or `load`")?;
                let mut history = History::new(interval, capacity, emu);
                history.take(emu, frames);
                self.history = Some(history);
            }
            "stop" => self.history = None,
            "status" => {}
            other => return Err(format!("unknown action: {other} (start, stop, status)")),
        }
        let now = self.emu.as_ref().map_or(0, |e| e.cpu.cycles);
        Ok(match &self.history {
            Some(h) => Value::object()
                .with("recording", true)
                .with("checkpoints", h.checkpoints.len())
                .with("oldest", h.checkpoints.front().map_or(now, |c| c.cycles))
                .with("newest", h.checkpoints.back().map_or(now, |c| c.cycles))
                .with("current", now)
                .with("interval", h.interval)
                .with(
                    "bytes",
                    h.checkpoints
                        .iter()
                        .map(|c| c.memory.bytes() + 320 * 240 * 2)
                        .sum::<usize>(),
                ),
            None => Value::object().with("recording", false),
        })
    }

    /// `step_back`: one instruction back.
    pub(super) fn step_back(&mut self) -> Reply {
        if self.history.is_none() {
            return Err("the history is not started (history start)".to_owned());
        }
        let now = self.emu()?.cpu.cycles;
        if now == 0 {
            return Err("already at the start".to_owned());
        }
        self.history_to(now - 1)?;
        self.position()
    }

    /// `history_goto`: goes back to a recorded moment.
    pub(super) fn history_goto(&mut self, req: &Value) -> Reply {
        let cycles = u64::from(super::number(req, "cycles")?);
        self.history_to(cycles)?;
        self.position()
    }

    /// `reverse_continue`: goes back to the previous breakpoint or watchpoint, or to the start of the history.
    pub(super) fn reverse_continue(&mut self) -> Reply {
        let now = self.emu()?.cpu.cycles;
        let mut upper = now;
        loop {
            // Last restore point strictly before `upper`.
            let before = {
                let history = self
                    .history
                    .as_ref()
                    .ok_or("the history is not started (history start)")?;
                history
                    .checkpoints
                    .iter()
                    .rev()
                    .find(|c| c.cycles < upper)
                    .map(|c| c.cycles)
            };
            let Some(start) = before else {
                // Nothing more before: we go back to the start of the history.
                let oldest = self
                    .history
                    .as_ref()
                    .and_then(|h| h.checkpoints.front().map(|c| c.cycles))
                    .unwrap_or(0);
                self.history_to(oldest)?;
                return Ok(self
                    .position()?
                    .with("stop", Value::object().with("kind", "history_start")));
            };
            self.restore_before(start)?;
            let mut hits = Vec::new();
            // The points are active during this scan: we want to know where they would have stopped execution.
            self.emu
                .as_mut()
                .ok_or("no device")?
                .suspend_debugging(false);
            self.replay_to(upper - 1, Some(&mut hits))?;
            if let Some((cycles, stop)) = hits.into_iter().rfind(|(c, _)| *c < upper && *c < now) {
                self.history_to(cycles)?;
                if stop.get("kind").and_then(Value::as_str) == Some("breakpoint") {
                    self.emu
                        .as_mut()
                        .ok_or("no device")?
                        .stopped_at_breakpoint();
                }
                return Ok(self.position()?.with("stop", stop));
            }
            upper = start;
        }
    }
}
