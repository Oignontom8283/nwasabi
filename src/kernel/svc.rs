//! System calls (`svc #N`): Epsilon kernel numbers and private nwasabi calls.
//!
//! Calling convention: arguments in `r0`–`r3` then on the stack, result in `r0` (`r0:r1`
//! for 64 bits, `s0` for a float).

use super::display::Rect;
use super::{ClockMode, FRAME_US, Kernel, KernelStop, event_text, keyboard::EVENT_NONE};
use crate::cpu::{Bus, BusFault, Cpu, Hooks, SvcAction};
use crate::link::runtime::{SVC_DRAW_STRING, SVC_EXIT, SVC_SBRK, SVC_WRITE};

/// Maximum length of a string read from the app's memory.
const MAX_STRING: u32 = 4096;
/// Maximum length of a `write`.
const MAX_WRITE: u32 = 1 << 16;
/// Maximum size of a flash programming in a single call.
const MAX_FLASH_WRITE: u32 = 1 << 20;
/// Size of the copied serial number, final zero included.
const SERIAL_BUFFER: usize = 17;

fn read_bytes<B: Bus>(bus: &mut B, address: u32, count: u32) -> Result<Vec<u8>, BusFault> {
    let mut bytes = vec![0u8; count as usize];
    bus.read_block(address, &mut bytes)?;
    Ok(bytes)
}

fn read_c_string<B: Bus>(bus: &mut B, address: u32) -> Result<Vec<u8>, BusFault> {
    let mut out = Vec::new();
    for i in 0..MAX_STRING {
        match bus.read8(address.wrapping_add(i))? {
            0 => break,
            byte => out.push(byte),
        }
    }
    Ok(out)
}

/// `eadk_event_copy_text(id, buffer, size)`: copies the event text like `strlcpy`
/// (truncated, final zero) and returns the length of the whole text; 0 without text or if the buffer is not
/// usable.
fn copy_event_text<B: Bus>(bus: &mut B, id: u32, buffer: u32, size: u32) -> u32 {
    let Some(text) = event_text::event_text(id) else {
        return 0;
    };
    let bytes = text.as_bytes();
    if size > 0 {
        let count = bytes.len().min(size as usize - 1);
        let mut out = bytes[..count].to_vec();
        out.push(0);
        if bus.write_block(buffer, &out).is_err() {
            return 0;
        }
    }
    bytes.len() as u32
}

fn set_u64(cpu: &mut Cpu, value: u64) {
    cpu.regs.r[0] = value as u32;
    cpu.regs.r[1] = (value >> 32) as u32;
}

impl Kernel {
    fn stop_with(&mut self, stop: KernelStop) -> SvcAction {
        self.stop = Some(stop);
        SvcAction::HandledAndStop
    }

    /// `eadk_event_get`: returns the oldest event, or waits (by redoing the call on
    /// resume) until the timeout expires.
    fn event_get<B: Bus>(&mut self, cpu: &mut Cpu, bus: &mut B) -> Result<SvcAction, BusFault> {
        let now = self.micros(cpu.cycles);
        let pointer = cpu.regs.r[0];
        let wait = match self.wait {
            Some(wait) => wait,
            None => {
                let timeout_ms = bus.read32(pointer)? as i32;
                let wait = super::EventWait {
                    started_us: now,
                    timeout_ms,
                };
                self.wait = Some(wait);
                wait
            }
        };
        let elapsed_ms = ((now - wait.started_us) / 1000) as i64;
        let remaining = i64::from(wait.timeout_ms) - elapsed_ms;
        let event = self.next_event(now);
        if event.is_some() || (wait.timeout_ms >= 0 && remaining <= 0) {
            self.wait = None;
            let left = if wait.timeout_ms < 0 {
                wait.timeout_ms
            } else {
                remaining.max(0) as i32
            };
            bus.write32(pointer, left as u32)?;
            cpu.regs.r[0] = u32::from(event.unwrap_or(EVENT_NONE));
            return Ok(SvcAction::Handled);
        }
        // Nothing to return: the call will be redone (the `svc` instruction is 2 bytes).
        cpu.regs.pc = cpu.regs.pc.wrapping_sub(2);
        let timeout_ms = (wait.timeout_ms >= 0).then_some(remaining as u32);
        // Resume at the latest when the held key must repeat.
        let remaining_ms = match (timeout_ms, self.repeat_remaining_ms(now)) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        Ok(self.stop_with(KernelStop::WaitEvent { remaining_ms }))
    }

    /// `msleep` and `usleep`. Virtual clock: time jumps by the requested duration. Host clock:
    /// the end of the wait is set and the call is redone (like `event_get`) until the host has
    /// advanced time to that point; when paused, the wait therefore never ends.
    fn sleep(&mut self, cpu: &mut Cpu, duration_us: u64) -> SvcAction {
        let ms = duration_us.div_ceil(1000) as u32;
        if self.config.clock == ClockMode::Virtual {
            self.advance_time(duration_us);
            return self.stop_with(KernelStop::Sleep { ms });
        }
        let now = self.micros(cpu.cycles);
        let deadline = *self.sleep_until_us.get_or_insert(now + duration_us);
        if now >= deadline {
            self.sleep_until_us = None;
            return SvcAction::Handled;
        }
        // The `svc` instruction is 2 bytes: it will be redone on resume.
        cpu.regs.pc = cpu.regs.pc.wrapping_sub(2);
        let remaining = (deadline - now).div_ceil(1000) as u32;
        self.stop_with(KernelStop::Sleep { ms: remaining })
    }

    /// `shiftAlphaStatus`: 1 shift, 2 alpha, 4 alpha lock (3 and 5: shift with one of the two).
    fn shift_alpha(&self) -> u32 {
        let (shift, alpha, lock) = self.keyboard.modifiers();
        u32::from(shift) | if lock { 4 } else { 2 * u32::from(alpha) }
    }

    fn set_shift_alpha(&mut self, status: u32) {
        self.keyboard
            .set_modifiers(status & 1 != 0, status & 6 != 0, status & 4 != 0);
    }

    /// Erases a sector of the external flash (`Ion::Device::Flash::EraseSector`): 8 sectors of 4 KiB,
    /// one of 32 KiB, then sectors of 64 KiB. False if the sector does not exist or is part
    /// of what the kernel protects.
    fn erase_sector<B: Bus>(&mut self, bus: &mut B, sector: u32) -> bool {
        let (start, len) = match sector {
            0..=7 => (sector * 0x1000, 0x1000),
            8 => (0x8000, 0x8000),
            9..=135 => ((sector - 8) * 0x1_0000, 0x1_0000),
            _ => return false,
        };
        let start = crate::profile::EXTERNAL_FLASH_BASE + start;
        start >= self.flash_protected_end && bus.privileged_write(start, &vec![0xff; len as usize])
    }

    /// Programs the external flash (`Ion::Device::Flash::WriteMemory`): a write can only turn
    /// bits to 0, only erasing a sector sets them back to 1.
    fn write_flash<B: Bus>(
        &mut self,
        bus: &mut B,
        destination: u32,
        source: u32,
        length: u32,
    ) -> Result<bool, BusFault> {
        let end = destination.checked_add(length);
        let in_flash = destination >= self.flash_protected_end
            && end.is_some_and(|end| {
                end <= crate::profile::EXTERNAL_FLASH_BASE + crate::profile::EXTERNAL_FLASH_SIZE
            });
        if !in_flash || length > MAX_FLASH_WRITE {
            return Ok(false);
        }
        let new = read_bytes(bus, source, length)?;
        let mut data = read_bytes(bus, destination, length)?;
        for (old, new) in data.iter_mut().zip(new) {
            *old &= new;
        }
        Ok(bus.privileged_write(destination, &data))
    }

    fn handle<B: Bus>(
        &mut self,
        number: u8,
        cpu: &mut Cpu,
        bus: &mut B,
    ) -> Result<SvcAction, BusFault> {
        self.svc_counts[usize::from(number)] += 1;
        let [r0, r1, r2, r3] = [cpu.regs.r[0], cpu.regs.r[1], cpu.regs.r[2], cpu.regs.r[3]];
        if self.keyboard.exit_requested() {
            self.keyboard.clear_exit_request();
            return Ok(self.stop_with(KernelStop::HomePressed));
        }
        match number {
            0 => cpu.regs.r[0] = self.status.clearance_level,
            // Brightness fits in 4 bits: read and written in steps of 16 (writing 100 then reading gives 96).
            1 => cpu.regs.r[0] = u32::from(self.status.brightness >> 4 << 4),
            2 => self.status.brightness = (r0 as u8) >> 4 << 4,
            3 => cpu.regs.r[0] = u32::from(self.status.battery_charging),
            4 => cpu.regs.r[0] = u32::from(self.status.battery_level),
            5 => cpu.regs.s[0] = self.status.battery_voltage.to_bits(),
            18 => {
                let bytes = self.display.pull_bytes(Rect::from_registers(r0, r1));
                bus.write_block(r2, &bytes)?;
            }
            19 => {
                let rect = Rect::from_registers(r0, r1);
                let bytes = read_bytes(bus, r2, rect.area().saturating_mul(2))?;
                self.display.push_bytes(rect, &bytes);
            }
            20 => self.display.fill(Rect::from_registers(r0, r1), r2 as u16),
            21 => {
                // Virtual clock: jump to the next frame. Host clock: the host
                // sets the pace (one frame per call to `run`), time is not touched.
                if self.config.clock == ClockMode::Virtual {
                    let now = self.micros(cpu.cycles);
                    self.advance_time(FRAME_US - now % FRAME_US);
                }
                self.frames += 1;
                cpu.regs.r[0] = 1;
                return Ok(self.stop_with(KernelStop::Frame));
            }
            23 => return self.event_get(cpu, bus),
            22 => cpu.regs.r[0] = copy_event_text(bus, r0, r1, r2),
            24 => cpu.regs.r[0] = u32::from(event_text::is_defined(r0)),
            29 => cpu.regs.r[0] = self.status.fcc_id_address,
            33 | 34 => set_u64(cpu, self.keyboard.state()),
            39 => cpu.regs.r[0] = self.status.pcb_version,
            45 => cpu.regs.r[0] = self.random_next(),
            46 => return Ok(self.stop_with(KernelStop::Reset)),
            47 => {
                let mut text = self.status.serial_number.clone().into_bytes();
                text.resize(SERIAL_BUFFER - 1, 0);
                text.push(0);
                for (i, byte) in text.into_iter().enumerate() {
                    bus.write8(r0.wrapping_add(i as u32), byte)?;
                }
            }
            48 => set_u64(cpu, self.micros(cpu.cycles) / 1000),
            49 => return Ok(self.sleep(cpu, u64::from(r0) * 1000)),
            50 => return Ok(self.sleep(cpu, u64::from(r0))),
            52 => cpu.regs.r[0] = u32::from(self.status.usb_plugged),
            56 => cpu.regs.r[0] = u32::from(self.status.compilation_flags),
            57 => cpu.regs.r[0] = self.status.bootloader_crc,
            59 => cpu.regs.r[0] = u32::from(self.status.last_reset_type),
            // No visible effect in the emulator: authorization level updates,
            // circuit breaker, CRC, event text, shift/alpha state, LED, standby,
            // USB, long press. They return 0.
            // Empty entries of the kernel table: the call is ignored, registers stay intact.
            25 | 40 | 41 => {}
            55 => cpu.regs.r[0] = self.repeat_count,
            26 => self.set_shift_alpha(r0),
            28 => cpu.regs.r[0] = self.shift_alpha(),
            30 => cpu.regs.r[0] = u32::from(self.erase_sector(bus, r0)),
            32 => cpu.regs.r[0] = u32::from(self.write_flash(bus, r0, r1, r2)?),
            6..=17 | 27 | 31 | 35..=38 | 42..=44 | 51 | 53..=54 | 58 => {
                cpu.regs.r[0] = 0;
            }
            SVC_DRAW_STRING => {
                let text = read_c_string(bus, r0)?;
                let (x, y) = (r1 & 0xffff, r1 >> 16);
                let background = bus.read32(cpu.regs.sp)? as u16;
                self.display
                    .draw_text(&text, x, y, r2 & 0xff != 0, r3 as u16, background);
            }
            SVC_SBRK => {
                let wanted = i64::from(self.brk) + i64::from(r0 as i32);
                if wanted < i64::from(self.heap.0) || wanted > i64::from(self.heap.1) {
                    cpu.regs.r[0] = u32::MAX;
                } else {
                    cpu.regs.r[0] = self.brk;
                    self.brk = wanted as u32;
                }
            }
            SVC_WRITE => {
                let length = r2.min(MAX_WRITE);
                let bytes = read_bytes(bus, r1, length)?;
                self.write_stdout(&bytes);
                cpu.regs.r[0] = length;
            }
            SVC_EXIT => return Ok(self.stop_with(KernelStop::Exited(r0 as i32))),
            _ if self.config.strict_svc => {
                return Ok(self.stop_with(KernelStop::UnknownSvc(number)));
            }
            // On the device, a number outside the table is ignored: nothing changes.
            _ => self.unknown_svcs += 1,
        }
        Ok(SvcAction::Handled)
    }
}

impl Hooks for Kernel {
    fn on_svc<B: Bus>(&mut self, imm8: u8, cpu: &mut Cpu, bus: &mut B) -> SvcAction {
        let entry = self.svc_log.is_some().then(|| {
            let r = &cpu.regs;
            // `pc` has already advanced by 2 bytes: the instruction is just before.
            (r.pc.wrapping_sub(2), [r.r[0], r.r[1], r.r[2], r.r[3]])
        });
        let result = self.handle(imm8, cpu, bus);
        if let (Some((pc, args)), Some(log)) = (entry, self.svc_log.as_mut()) {
            log.push(super::SvcCall {
                seq: 0,
                number: imm8,
                pc,
                args,
                ret: cpu.regs.r[0],
                frame: self.frames,
            });
        }
        match result {
            Ok(action) => action,
            Err(fault) => self.stop_with(KernelStop::BusFault(fault)),
        }
    }
}
