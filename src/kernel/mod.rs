//! The simulated kernel: what answers in place of Epsilon when the app runs `svc`.
//!
//! No Epsilon code is used: only the behavior observable at the boundaries is reproduced
//! (returned values, screen, keyboard, time).
//!
//! The kernel implements [`Hooks`](crate::cpu::Hooks): the processor gives it each `svc`. When
//! the call must give control back to the host (frame ready, wait, end of the app...), the kernel
//! requests a stop and the host reads the reason with [`Kernel::take_stop`].

pub mod display;
pub mod event_text;
pub mod font;
pub mod keyboard;
mod state;
mod svc;
#[cfg(test)]
mod tests;

use crate::cpu::BusFault;
use crate::device::FCC_ID_OFFSET;
use crate::profile::FirmwareProfile;

pub use display::{Display, Rect};
pub use keyboard::{HomeBehavior, Key, Keyboard};

/// Duration of a screen frame (60 Hz), in microseconds.
pub const FRAME_US: u64 = 16_667;

/// Why the kernel gave control back to the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelStop {
    /// The app waits for the end of the frame (`eadk_display_wait_for_vblank`): the screen is ready.
    Frame,
    /// The app sleeps; virtual time has already advanced by `ms` milliseconds.
    Sleep { ms: u32 },
    /// The app waits for an event. `remaining_ms` is the remaining delay (`None`: no end).
    /// The call will be redone when the host resumes execution.
    WaitEvent { remaining_ms: Option<u32> },
    /// The app has finished (return from `main`) with this code.
    Exited(i32),
    /// The kernel took control back: restart requested by the app (`reset_core`).
    Reset,
    /// The user left the app (`Home` key).
    HomePressed,
    /// A pointer given by the app is outside memory.
    BusFault(BusFault),
    /// Unknown system call (with [`KernelConfig::strict_svc`]).
    UnknownSvc(u8),
}

/// Where the time that the app sees comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClockMode {
    /// Virtual, deterministic time: it advances with the executed instructions (the processor frequency) and
    /// with the app's waits (`msleep`, frame). This is the mode of tests and of the command
    /// line: same run, same result, without ever waiting.
    #[default]
    Virtual,
    /// Host time: time only advances through [`Kernel::advance_time`], which the host calls with the
    /// time actually elapsed. The app's waits (`msleep`, events) therefore last the
    /// requested time, and if the host pauses the simulation without advancing the clock, the app
    /// does not see time pass.
    Host,
}

/// Speed of the emulated processor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CpuSpeed {
    /// The frequency of the emulated model (192 MHz on N0110 and N0115, 540 MHz on N0120).
    #[default]
    Model,
    /// The frequency chosen by [`KernelConfig::custom_mhz`].
    Custom,
    /// No limit: the host runs the app as fast as it can. Virtual time ([`ClockMode::Virtual`]
    /// clock) keeps following the model's frequency.
    Max,
}

/// Default custom frequency: that of the N0110.
pub const DEFAULT_CUSTOM_MHZ: u32 = 192;

/// Settings of the simulated kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelConfig {
    /// Origin of time (see [`ClockMode`]).
    pub clock: ClockMode,
    /// Processor speed: it links executed instructions to virtual time, and it is what
    /// the host applies to limit what an app runs per real second.
    pub speed: CpuSpeed,
    /// Frequency in MHz used when `speed` is [`CpuSpeed::Custom`]; ignored otherwise. It starts
    /// at [`DEFAULT_CUSTOM_MHZ`] and can be changed at any time.
    pub custom_mhz: u32,
    /// An unknown system call stops the app. Otherwise it changes nothing and execution continues.
    pub strict_svc: bool,
    /// `write` (C standard output) also draws the text at the top of the screen, like the device.
    pub stdout_to_screen: bool,
    /// Seed of the random generator (same seed, same sequence: reproducible runs).
    pub random_seed: u32,
}

impl Default for KernelConfig {
    fn default() -> Self {
        Self {
            clock: ClockMode::Virtual,
            speed: CpuSpeed::Model,
            custom_mhz: DEFAULT_CUSTOM_MHZ,
            strict_svc: true,
            stdout_to_screen: true,
            random_seed: 0x1234_5678,
        }
    }
}

/// What the device answers about itself (modifiable by the host).
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceStatus {
    pub brightness: u8,
    pub battery_level: u8,
    pub battery_voltage: f32,
    pub battery_charging: bool,
    pub usb_plugged: bool,
    pub clearance_level: u32,
    pub pcb_version: u32,
    pub serial_number: String,
    /// Address in memory of the FCC ID string.
    pub fcc_id_address: u32,
    pub compilation_flags: u16,
    pub bootloader_crc: u32,
    pub last_reset_type: u8,
    /// Processor frequency in MHz (links instructions to virtual time).
    pub cpu_mhz: u32,
}

/// Value of `COMPILATION_FLAGS` read from the Epsilon 26.4.0 kernel of the three models.
const COMPILATION_FLAGS: u16 = 8;

impl DeviceStatus {
    /// Plausible values for a new device, taken from the firmware profile.
    pub fn from_profile(profile: &FirmwareProfile) -> Self {
        Self {
            brightness: 240,
            battery_level: 4,
            battery_voltage: 4.0,
            battery_charging: false,
            usb_plugged: false,
            clearance_level: 1,
            pcb_version: profile.pcb_version,
            serial_number: profile.serial_number.clone(),
            fcc_id_address: profile.active().userland_header + FCC_ID_OFFSET,
            compilation_flags: COMPILATION_FLAGS,
            bootloader_crc: 0,
            last_reset_type: 0,
            cpu_mhz: profile.cpu_mhz,
        }
    }
}

/// Event wait in progress (the system call is redone at each resume).
#[derive(Debug, Clone, Copy)]
struct EventWait {
    started_us: u64,
    /// Delay requested by the app (milliseconds), negative: no limit.
    timeout_ms: i32,
}

/// The simulated kernel.
#[derive(Debug, Clone)]
pub struct Kernel {
    pub config: KernelConfig,
    pub display: Display,
    pub keyboard: Keyboard,
    pub status: DeviceStatus,
    /// Text written by the app to standard output.
    pub stdout: Vec<u8>,
    /// Number of completed frames (`wait_for_vblank`).
    pub frames: u64,
    /// Unknown system calls encountered when `strict_svc` is false.
    pub unknown_svcs: u32,
    /// Number of calls of each system call, by number (statistics).
    pub svc_counts: Vec<u32>,
    /// Log of the latest system calls (arguments and return), `None` until requested.
    pub svc_log: Option<SvcLog>,
    extra_us: u64,
    /// End of the wait in progress (`msleep`, `usleep`) with the host clock.
    sleep_until_us: Option<u64>,
    /// Instant of the last event given to the app for the repeating key.
    repeat_since_us: Option<u64>,
    /// Number of repeats of the event since it was first sent (`long_press_counter`).
    repeat_count: u32,
    random: u32,
    heap: (u32, u32),
    brk: u32,
    /// End (exclusive) of what the app cannot erase or write in the external flash: the
    /// firmware and the installed apps. Beyond it, it can program the flash (see `svc` 30 and 32).
    pub flash_protected_end: u32,
    stop: Option<KernelStop>,
    wait: Option<EventWait>,
}

/// A system call recorded by the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SvcCall {
    /// Rank of the call since the start of the log.
    pub seq: u64,
    pub number: u8,
    /// Address of the `svc` instruction.
    pub pc: u32,
    /// r0 to r3 on entry.
    pub args: [u32; 4],
    /// r0 on return.
    pub ret: u32,
    /// Current frame (number of completed frames).
    pub frame: u64,
}

/// The latest system calls, the oldest being dropped beyond `SvcLog::CAPACITY`.
#[derive(Debug, Clone, Default)]
pub struct SvcLog {
    pub calls: std::collections::VecDeque<SvcCall>,
    pub total: u64,
}

impl SvcLog {
    pub const CAPACITY: usize = 2000;

    fn push(&mut self, mut call: SvcCall) {
        call.seq = self.total;
        self.total += 1;
        if self.calls.len() == Self::CAPACITY {
            self.calls.pop_front();
        }
        self.calls.push_back(call);
    }
}

/// Delay before the first repeat of a key, then between two repeats (milliseconds):
/// read from the Epsilon 26.4.0 kernel.
const REPEAT_FIRST_MS: u64 = 299;
const REPEAT_NEXT_MS: u64 = 50;

/// Maximum kept size of the standard output.
const MAX_STDOUT: usize = 1 << 20;

impl Kernel {
    pub fn new(config: KernelConfig, status: DeviceStatus) -> Self {
        Self {
            display: Display::new(),
            keyboard: Keyboard::new(),
            stdout: Vec::new(),
            frames: 0,
            unknown_svcs: 0,
            svc_counts: vec![0; 256],
            svc_log: None,
            extra_us: 0,
            sleep_until_us: None,
            repeat_since_us: None,
            repeat_count: 0,
            random: config.random_seed.max(1),
            heap: (0, 0),
            brk: 0,
            flash_protected_end: crate::profile::EXTERNAL_FLASH_BASE,
            stop: None,
            wait: None,
            config,
            status,
        }
    }

    /// Sets the app heap `[start, end)` and places the program break there.
    pub fn set_heap(&mut self, start: u32, end: u32) {
        self.heap = (start, end);
        self.brk = start;
    }

    /// Current heap limit.
    pub fn program_break(&self) -> u32 {
        self.brk
    }

    /// Processor cycles per microsecond, that is its frequency in MHz, according to the chosen
    /// speed (at least 1). For [`CpuSpeed::Max`], the model's frequency.
    pub fn cycles_per_us(&self) -> u32 {
        match self.config.speed {
            CpuSpeed::Custom => self.config.custom_mhz,
            CpuSpeed::Model | CpuSpeed::Max => self.status.cpu_mhz,
        }
        .max(1)
    }

    /// The frequency that the host must apply in MHz, or `None` if the speed is not limited.
    pub fn limit_mhz(&self) -> Option<u32> {
        (self.config.speed != CpuSpeed::Max).then(|| self.cycles_per_us())
    }

    /// Time elapsed since startup, in microseconds, for `cycles` processor cycles already
    /// executed. With the host clock, instructions count for nothing in it.
    pub fn micros(&self, cycles: u64) -> u64 {
        match self.config.clock {
            ClockMode::Virtual => cycles / u64::from(self.cycles_per_us()) + self.extra_us,
            ClockMode::Host => self.extra_us,
        }
    }

    /// Makes time pass without executing instructions. With the host clock, this is the only
    /// way to advance time: the host passes the time actually elapsed, and nothing during a
    /// pause.
    pub fn advance_time(&mut self, us: u64) {
        self.extra_us = self.extra_us.saturating_add(us);
    }

    /// The next event for the app at instant `now_us`: the oldest pending one, otherwise
    /// the repeat of the held key when its delay has elapsed.
    fn next_event(&mut self, now_us: u64) -> Option<u16> {
        if let Some(event) = self.keyboard.pop_event() {
            self.repeat_since_us = (self.keyboard.repeating() == Some(event)).then_some(now_us);
            self.repeat_count = 0;
            return Some(event);
        }
        let Some(event) = self.keyboard.repeating() else {
            self.repeat_since_us = None;
            self.repeat_count = 0;
            return None;
        };
        let since = self.repeat_since_us?;
        if now_us >= since + self.repeat_delay_ms() * 1000 {
            self.repeat_since_us = Some(now_us);
            self.repeat_count += 1;
            return Some(event);
        }
        None
    }

    fn repeat_delay_ms(&self) -> u64 {
        if self.repeat_count > 0 {
            REPEAT_NEXT_MS
        } else {
            REPEAT_FIRST_MS
        }
    }

    /// Milliseconds before the next repeat (at least 1), if one is coming.
    fn repeat_remaining_ms(&self, now_us: u64) -> Option<u32> {
        self.keyboard.repeating()?;
        let due = self.repeat_since_us? + self.repeat_delay_ms() * 1000;
        Some(due.saturating_sub(now_us).div_ceil(1000).max(1) as u32)
    }

    /// Forgets the waits in progress (event, `msleep`): to be called when the app restarts from scratch.
    pub fn reset_waits(&mut self) {
        self.wait = None;
        self.repeat_since_us = None;
        self.repeat_count = 0;
        self.sleep_until_us = None;
        self.stop = None;
    }

    /// Takes the reason why the kernel gave control back, if there is one.
    pub fn take_stop(&mut self) -> Option<KernelStop> {
        self.stop.take()
    }

    fn random_next(&mut self) -> u32 {
        // xorshift32
        let mut x = self.random;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.random = x;
        x
    }

    fn write_stdout(&mut self, bytes: &[u8]) {
        let room = MAX_STDOUT.saturating_sub(self.stdout.len());
        self.stdout
            .extend_from_slice(&bytes[..bytes.len().min(room)]);
        if self.config.stdout_to_screen {
            self.display.draw_text(bytes, 0, 0, false, 0, 0xffff);
        }
    }
}
