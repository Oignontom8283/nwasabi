//! The emulator: a device, a processor and the simulated kernel, put together to run an
//! application `.nwa`.
//!
//! Execution is cooperative: [`Emulator::run`] advances the application until a point where
//! the host must step in (frame ready, waiting for an event, end...) and says why it
//! stopped. The core never sleeps and never reads a clock: it is up to the host to let
//! time pass ([`Kernel::advance_time`]).

use std::collections::HashMap;
use std::sync::Arc;

use crate::cpu::{Cpu, Stop};
use crate::debuginfo::DebugInfo;
use crate::device::{DeviceImage, EXIT_STUB_OFFSET};
use crate::elf::SymbolKind;
use crate::formats::nfd::{self, Segment};
use crate::kernel::{DeviceStatus, Kernel, KernelConfig, KernelStop};
use crate::link::{LinkOptions, LinkedApp, Origin, link};
use crate::memory::access;
use crate::profile::{FirmwareProfile, Model};
use crate::settings::Settings;
use crate::storage::{Fs, Storage};

mod error;
mod stops;
mod usage;

pub use error::EmulatorError;
pub use stops::{Breakpoint, Compare, Condition, Fault, RunStop};
pub use usage::{Span, Usage};

/// Number of instructions between two samples of the execution profile (approximately).
const PROFILE_SLICE: u64 = 509;

/// A segment in a few words, for an error message.
fn describe(segment: &Segment) -> String {
    format!(
        "`{}` (0x{:08x}..0x{:08x})",
        segment.name,
        segment.address,
        segment.end()
    )
}

/// A device running an application.
pub struct Emulator {
    pub device: DeviceImage,
    pub cpu: Cpu,
    pub kernel: Kernel,
    storage: Storage,
    app: Option<LinkedApp>,
    /// The bytes given to [`Emulator::install_nwa`] (to save the state, see `snapshot`).
    source: Option<AppSource>,
    /// Bytes placed in flash apart from the application (see [`Emulator::install_flash`]).
    flash: Vec<Segment>,
    /// The application's debug information, read on first request (`Some(None)`: the application has none).
    debug: Option<Option<Arc<DebugInfo>>>,
    /// Addresses where execution stops before the instruction (see [`Emulator::add_breakpoint`]).
    breakpoints: Vec<Breakpoint>,
    /// The breakpoint where execution just stopped: the instruction there runs on the next `run`.
    resume_from: Option<u32>,
    /// Samples of the execution profile: `None` while it is not started, otherwise the number of times each
    /// address was the one of the current instruction when a slice ended.
    profile: Option<HashMap<u32, u64>>,
    /// Address of the faulting instruction of the last fault.
    pub last_fault_pc: u32,
    /// Breakpoints and watchpoints ignored (during a history replay).
    debugging_suspended: bool,
}

/// The installed `.nwa` file and its external data, as given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSource {
    pub nwa: Vec<u8>,
    pub data: Option<Vec<u8>>,
    /// The bytes placed in flash apart (`.nfd`), which the application expects at fixed addresses.
    pub flash: Vec<Segment>,
}

impl Emulator {
    /// Device of the requested model, with the default firmware profile.
    pub fn new(model: Model) -> Result<Self, EmulatorError> {
        Self::with_profile(FirmwareProfile::default_for(model), KernelConfig::default())
    }

    pub fn with_profile(
        profile: FirmwareProfile,
        config: KernelConfig,
    ) -> Result<Self, EmulatorError> {
        let status = DeviceStatus::from_profile(&profile);
        let storage = Storage::new(profile.storage_address, profile.storage_size);
        let device = DeviceImage::new(profile)?;
        Ok(Self {
            device,
            cpu: Cpu::new(),
            kernel: Kernel::new(config, status),
            storage,
            app: None,
            source: None,
            flash: Vec::new(),
            debug: None,
            breakpoints: Vec::new(),
            resume_from: None,
            profile: None,
            last_fault_pc: 0,
            debugging_suspended: false,
        })
    }

    /// Links a `.nwa` (with its optional external data), installs it in flash and prepares it
    /// to start.
    pub fn install_nwa(
        &mut self,
        nwa: &[u8],
        external_data: Option<&[u8]>,
    ) -> Result<(), EmulatorError> {
        let layout = self.device.app_layout();
        let app = link(nwa, external_data, &layout, &LinkOptions::default())?;
        let installed = app.flash_start..app.flash_start + app.installed_size();
        if let Some(segment) = self
            .flash
            .iter()
            .find(|s| s.address < installed.end && installed.start < s.end())
        {
            return Err(EmulatorError::Flash(format!(
                "the application (0x{:08x}..0x{:08x}) overlaps segment {}",
                installed.start,
                installed.end,
                describe(segment)
            )));
        }
        self.device.install(&app)?;
        self.kernel.flash_protected_end = self.device.next_app_address();
        self.app = Some(app);
        self.debug = None;
        self.source = Some(AppSource {
            nwa: nwa.to_vec(),
            data: external_data.map(<[u8]>::to_vec),
            flash: self.flash.clone(),
        });
        self.launch()
    }

    /// Places bytes in external flash, as they are flashed separately with a USB tool: a big
    /// program or data that the application expects at fixed addresses. The segments
    /// add to the ones already placed (a segment at the same address replaces the old one). They cannot
    /// overlap the firmware or the installed applications: place them after the application.
    pub fn install_flash(&mut self, segments: Vec<Segment>) -> Result<(), EmulatorError> {
        nfd::check_all(&segments).map_err(EmulatorError::Flash)?;
        let protected = self.device.next_app_address();
        for segment in &segments {
            if segment.address < protected {
                return Err(EmulatorError::Flash(format!(
                    "segment {} overlaps the firmware or an installed application (up to 0x{protected:08x})",
                    describe(segment)
                )));
            }
        }
        for segment in segments {
            self.flash.retain(|old| old.address != segment.address);
            self.device
                .memory
                .write_bytes(segment.address, &segment.data)
                .map_err(|e| EmulatorError::Flash(e.to_string()))?;
            self.flash.push(segment);
        }
        if let Some(source) = &mut self.source {
            source.flash = self.flash.clone();
        }
        self.kernel.flash_protected_end = protected;
        Ok(())
    }

    /// The breakpoint to resume from (see `resume_from`): to save before running code for the debugger, and to restore afterwards.
    pub fn resume_point(&self) -> Option<u32> {
        self.resume_from
    }

    pub fn set_resume_point(&mut self, point: Option<u32>) {
        self.resume_from = point;
    }

    /// The debug information of the application's source code (DWARF), if it has any.
    pub fn debug_info(&mut self) -> Option<Arc<DebugInfo>> {
        if self.debug.is_none() {
            let parsed = self.app.as_ref().and_then(|app| {
                let sections: Vec<(&str, &[u8])> = app
                    .debug
                    .iter()
                    .map(|s| (s.name.as_str(), s.data.as_slice()))
                    .collect();
                DebugInfo::from_sections(&sections)
                    .ok()
                    .flatten()
                    .map(|mut info| {
                        info.attach_symbols(
                            app.symbols.iter().map(|s| (s.address, s.name.as_str())),
                        );
                        Arc::new(info)
                    })
            });
            self.debug = Some(parsed);
        }
        self.debug.clone().flatten()
    }

    /// The segments placed in flash by [`Emulator::install_flash`].
    pub fn flash_segments(&self) -> &[Segment] {
        &self.flash
    }

    /// The calculator's files: readable and modifiable at any time between two
    /// calls to [`Emulator::run`], even while the application is running.
    pub fn fs(&mut self) -> Fs<'_> {
        self.storage.with(&mut self.device.memory)
    }

    /// The device settings (versions, name, FCC, battery...), modifiable at any time.
    pub fn settings(&mut self) -> Settings<'_> {
        Settings {
            device: &mut self.device,
            status: &mut self.kernel.status,
        }
    }

    /// The `.nwa` (and its external data) installed last, as given.
    pub fn app_source(&self) -> Option<&AppSource> {
        self.source.as_ref()
    }

    /// Range `[start, end)` of the files buffer in RAM.
    pub fn storage_range(&self) -> (u32, u32) {
        self.storage.range()
    }

    /// The application installed last.
    pub fn app(&self) -> Option<&LinkedApp> {
        self.app.as_ref()
    }

    /// (Re)starts the application: registers reset to zero, process stack, return from `main`
    /// to the end stub, execution from `_start`.
    pub fn launch(&mut self) -> Result<(), EmulatorError> {
        if self.device.exam_mode {
            return Err(EmulatorError::ExamMode);
        }
        let app = self.app.as_ref().ok_or(EmulatorError::NoApp)?;
        let profile = &self.device.profile;
        let exit_stub = profile.active().userland_header + EXIT_STUB_OFFSET;
        self.device.memory.clear_access();
        let _ = crate::scb::reset(&mut self.device.memory);
        self.kernel.reset_waits();
        self.cpu = Cpu::new();
        self.cpu.regs.sp = profile.process_stack_start;
        self.cpu.regs.lr = exit_stub | 1;
        self.cpu.regs.pc = app.entry & !1;
        self.kernel
            .set_heap(app.heap.address, app.heap.address + app.heap.size);
        Ok(())
    }

    /// Simulation time elapsed since the start, in microseconds: the one the application sees
    /// (`timing_millis`) and which drives its waits. It advances when the host lets time pass
    /// (see [`Kernel::advance_time`] and `ClockMode`), including while the application sleeps, and
    /// stays frozen as long as the host lets none pass (simulation paused).
    pub fn time_us(&self) -> u64 {
        self.kernel.micros(self.cpu.cycles)
    }

    /// The function that contains `address` (name, start, offset), from the symbols of the application and the runtime.
    pub fn symbol_at(&self, address: u32) -> Option<(&str, u32, u32)> {
        let address = address & !1;
        let mut best: Option<(&str, u32)> = None;
        for symbol in &self.app.as_ref()?.symbols {
            if symbol.kind != SymbolKind::Func || symbol.origin == Origin::ExternalData {
                continue;
            }
            let start = symbol.address & !1;
            let inside = address >= start && (address < start + symbol.size || symbol.size == 0);
            if inside && best.is_none_or(|(_, s)| start >= s) {
                best = Some((symbol.name.as_str(), start));
            }
        }
        best.map(|(name, start)| (name, start, address - start))
    }

    /// Ignores (or resumes) breakpoints, watchpoints and the profile: a history replay must neither
    /// stop on them nor count them.
    pub fn suspend_debugging(&mut self, suspended: bool) {
        self.debugging_suspended = suspended;
        self.device.memory.suspend_watches(suspended);
        self.resume_from = None;
    }

    /// Indicates that execution is stopped on the breakpoint at `pc`: resuming executes this instruction instead of
    /// stopping on it again.
    pub fn stopped_at_breakpoint(&mut self) {
        self.resume_from = Some(self.cpu.regs.pc);
    }

    /// Sets a breakpoint: `run` stops before executing the instruction at this address.
    pub fn add_breakpoint(&mut self, address: u32) {
        self.add_conditional_breakpoint(address, None);
    }

    /// Sets a breakpoint that only stops execution if the condition holds; setting another at the same address
    /// replaces the previous one (and its condition).
    pub fn add_conditional_breakpoint(&mut self, address: u32, condition: Option<Condition>) {
        let address = address & !1;
        self.breakpoints.retain(|b| b.address != address);
        self.breakpoints.push(Breakpoint { address, condition });
    }

    /// Removes a breakpoint; false if it did not exist.
    pub fn remove_breakpoint(&mut self, address: u32) -> bool {
        let before = self.breakpoints.len();
        self.breakpoints.retain(|b| b.address != address & !1);
        self.breakpoints.len() != before
    }

    /// The breakpoints set.
    pub fn breakpoints(&self) -> &[Breakpoint] {
        &self.breakpoints
    }

    /// Value of a core register by its number (0 to 15).
    fn register(&self, number: u8) -> u32 {
        match number {
            0..=12 => self.cpu.regs.r[usize::from(number)],
            13 => self.cpu.regs.sp,
            14 => self.cpu.regs.lr,
            _ => self.cpu.regs.pc,
        }
    }

    /// Does a breakpoint at `pc` apply?
    fn breakpoint_hits(&self, pc: u32) -> bool {
        self.breakpoints.iter().any(|b| {
            b.address == pc
                && b.condition
                    .is_none_or(|c| c.compare.test(self.register(c.register), c.value))
        })
    }

    /// Starts (or restarts, from zero) the execution profile: the address of the current instruction is sampled every
    /// few hundred instructions, which costs almost nothing.
    pub fn start_profile(&mut self) {
        self.profile = Some(HashMap::new());
    }

    /// Stops the profile and returns the samples (address, count), or nothing if it was not started.
    pub fn stop_profile(&mut self) -> Option<Vec<(u32, u64)>> {
        self.profile.take().map(|m| m.into_iter().collect())
    }

    /// The samples of the running profile (address, count), or `None` if it is not started.
    pub fn profile_samples(&self) -> Option<Vec<(u32, u64)>> {
        self.profile
            .as_ref()
            .map(|m| m.iter().map(|(&a, &n)| (a, n)).collect())
    }

    /// Executes a single instruction, even if a breakpoint is set there.
    pub fn step(&mut self) -> RunStop {
        self.resume_from = Some(self.cpu.regs.pc);
        self.run(1)
    }

    /// Executes at most `max_instructions` instructions of the application. A fault keeps the address of the faulting instruction
    /// (`last_fault_pc`) and fills the simulated processor's fault registers (see [`crate::scb`]).
    pub fn run(&mut self, max_instructions: u64) -> RunStop {
        let stop = self.run_inner(max_instructions);
        if let RunStop::Fault(fault) = &stop {
            self.last_fault_pc = match fault {
                Fault::Bus(_) => self.cpu.fault_pc,
                Fault::Unimplemented { pc, .. } | Fault::UsageFault { pc, .. } => *pc,
                _ => self.cpu.regs.pc,
            };
            crate::scb::record(&mut self.device.memory, fault, self.last_fault_pc);
        }
        stop
    }

    fn run_inner(&mut self, max_instructions: u64) -> RunStop {
        if self.kernel.keyboard.exit_requested() {
            self.kernel.keyboard.clear_exit_request();
            return RunStop::HomePressed;
        }
        // With a watchpoint, we advance instruction by instruction: to stop right after
        // the access (stopping point) and to know which instruction did it (address recorded).
        let breaks = !self.debugging_suspended && !self.breakpoints.is_empty();
        let stepwise = self.device.memory.is_watching() || breaks;
        if !stepwise {
            self.resume_from = None;
        }
        let mut stop = Stop::Budget;
        let mut left = max_instructions;
        while left > 0 {
            // With the profile started, we execute in slices of variable length (a prime number plus or minus
            // a few units: a fixed length would always land on the same place in a loop).
            let chunk = if stepwise {
                1
            } else if self.profile.is_some() && !self.debugging_suspended {
                left.min(PROFILE_SLICE + (self.cpu.cycles >> 3) % 31)
            } else {
                left
            };
            if stepwise {
                let pc = self.cpu.regs.pc;
                // The breakpoint where we stopped does not apply twice in a row to the same instruction.
                if self.resume_from.take() != Some(pc) && breaks && self.breakpoint_hits(pc) {
                    self.resume_from = Some(pc);
                    return RunStop::Breakpoint { pc };
                }
                self.device.memory.set_watch_pc(pc);
            }
            stop = self
                .cpu
                .run(&mut self.device.memory, &mut self.kernel, chunk);
            left -= chunk;
            if stop == Stop::Budget
                && !self.debugging_suspended
                && let Some(samples) = &mut self.profile
            {
                *samples.entry(self.cpu.regs.pc & !1).or_insert(0) += 1;
            }
            if let Some(hit) = self.device.memory.take_watch_stop() {
                return RunStop::Watchpoint(hit);
            }
            if stop != Stop::Budget {
                break;
            }
        }
        match stop {
            Stop::Budget => RunStop::Budget,
            Stop::Requested => match self.kernel.take_stop() {
                Some(KernelStop::Frame) => RunStop::Frame,
                Some(KernelStop::Sleep { ms }) => RunStop::Sleep { ms },
                Some(KernelStop::WaitEvent { remaining_ms }) => RunStop::WaitEvent { remaining_ms },
                Some(KernelStop::Exited(code)) => RunStop::Exited(code),
                Some(KernelStop::Reset) => RunStop::Reset,
                Some(KernelStop::HomePressed) => RunStop::HomePressed,
                Some(KernelStop::BusFault(f)) => {
                    // The access comes from a system call: the faulting instruction is the `svc`, just before `pc`.
                    self.cpu.fault_pc = self.cpu.regs.pc.wrapping_sub(2);
                    RunStop::Fault(Fault::Bus(f))
                }
                Some(KernelStop::UnknownSvc(n)) => RunStop::Fault(Fault::UnknownSvc(n)),
                None => RunStop::Budget,
            },
            Stop::BusFault(f) => RunStop::Fault(Fault::Bus(f)),
            Stop::Unimplemented { pc, halfword } => {
                RunStop::Fault(Fault::Unimplemented { pc, halfword })
            }
            Stop::UsageFault { pc, kind } => RunStop::Fault(Fault::UsageFault { pc, kind }),
            Stop::Breakpoint { imm8 } => RunStop::Fault(Fault::Breakpoint { imm8 }),
            Stop::WaitForInterrupt => RunStop::Fault(Fault::WaitForInterrupt),
        }
    }
}

impl Emulator {
    /// Measures heap and stack usage from the program's accesses (at a granularity of 32
    /// bytes). `None` while no application is installed.
    pub fn usage(&self) -> Option<Usage> {
        let app = self.app.as_ref()?;
        let profile = &self.device.profile;
        let heap = Span {
            start: app.heap.address,
            end: app.heap.address + app.heap.size,
        };
        let stack = Span {
            start: profile.apps_ram.1,
            end: profile.process_stack_start,
        };
        let memory = &self.device.memory;
        Some(Usage {
            heap,
            heap_break: self.kernel.program_break(),
            heap_high_water: memory
                .access_extent(heap.start, heap.end, access::WRITE)
                .map(|(_, high)| high),
            stack,
            stack_low_water: memory
                .access_extent(stack.start, stack.end, access::WRITE)
                .map(|(low, _)| low),
            sp: self.cpu.regs.sp,
        })
    }
}
