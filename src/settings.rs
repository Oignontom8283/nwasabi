//! The device settings, which can be changed at any time.
//!
//! Each setting lives where the device keeps it, and that is where it is changed: apps
//! see it as on a real device, either by reading memory (versions, device name), or through a
//! system call (FCC, serial number, battery...). A setting that
//! lives in flash (versions, name) is rewritten as a firmware update would do.

use crate::device::{DeviceError, DeviceImage};
use crate::kernel::DeviceStatus;
use crate::profile::{FirmwareProfile, Slot};

/// Access to the settings of a device (obtained by `Emulator::settings`).
pub struct Settings<'a> {
    pub(crate) device: &'a mut DeviceImage,
    pub(crate) status: &'a mut DeviceStatus,
}

impl Settings<'_> {
    /// The firmware profile (versions, addresses, names...).
    pub fn profile(&self) -> &FirmwareProfile {
        &self.device.profile
    }

    /// What the device answers about itself (battery, USB, brightness...).
    pub fn status(&self) -> &DeviceStatus {
        self.status
    }

    fn change(&mut self, change: impl FnOnce(&mut FirmwareProfile)) -> Result<(), DeviceError> {
        self.device.update_profile(change)?;
        // What the kernel answers through a system call follows the profile.
        let profile = &self.device.profile;
        self.status.pcb_version = profile.pcb_version;
        self.status.serial_number = profile.serial_number.clone();
        self.status.fcc_id_address =
            profile.active().userland_header + crate::device::FCC_ID_OFFSET;
        Ok(())
    }

    /// Changes several profile settings at once (restoring a saved state).
    pub fn change_all(
        &mut self,
        change: impl FnOnce(&mut FirmwareProfile),
    ) -> Result<(), DeviceError> {
        self.change(change)
    }

    /// Device name (empty: none), written in the persistent bytes in flash.
    pub fn set_device_name(&mut self, name: &str) -> Result<(), DeviceError> {
        self.change(|p| p.device_name = name.to_owned())
    }

    /// FCC ID returned by the `fcc_id` system call (31 characters at most).
    pub fn set_fcc_id(&mut self, fcc_id: &str) -> Result<(), DeviceError> {
        self.change(|p| p.fcc_id = fcc_id.to_owned())
    }

    pub fn set_pcb_version(&mut self, version: u32) -> Result<(), DeviceError> {
        self.change(|p| p.pcb_version = version)
    }

    /// Serial number: exactly 16 ASCII characters.
    pub fn set_serial_number(&mut self, serial: &str) -> Result<(), DeviceError> {
        self.change(|p| p.serial_number = serial.to_owned())
    }

    /// Epsilon version in the `KernelHeader` (7 characters at most, e.g. `26.4.0`). The expected
    /// userland version is not touched: see [`Settings::set_expected_userland_version`].
    pub fn set_software_version(&mut self, version: &str) -> Result<(), DeviceError> {
        self.change(|p| p.software_version = version.to_owned())
    }

    /// Userland version that the kernel expects (`UserlandHeader`).
    pub fn set_expected_userland_version(&mut self, version: &str) -> Result<(), DeviceError> {
        self.change(|p| p.expected_userland_version = version.to_owned())
    }

    /// Build commit identifier (7 characters at most).
    pub fn set_commit_hash(&mut self, hash: &str) -> Result<(), DeviceError> {
        self.change(|p| p.commit_hash = hash.to_owned())
    }

    /// Makes the two versions the same, as on an up-to-date device.
    pub fn set_version(&mut self, version: &str) -> Result<(), DeviceError> {
        self.change(|p| {
            p.software_version = version.to_owned();
            p.expected_userland_version = version.to_owned();
        })
    }

    pub fn set_security_level(&mut self, level: u32) -> Result<(), DeviceError> {
        self.change(|p| p.security_level = level)
    }

    /// Slot (A or B) that the device runs: changes the published address of the `UserlandHeader` and
    /// the apps region. Apps that are already installed stay in the other slot.
    pub fn set_active_slot(&mut self, slot: Slot) -> Result<(), DeviceError> {
        self.change(|p| p.active_slot = slot)
    }

    pub fn set_brightness(&mut self, brightness: u8) {
        self.status.brightness = brightness;
    }

    /// Battery level from 0 to 5 and voltage in volts.
    pub fn set_battery(&mut self, level: u8, voltage: f32, charging: bool) {
        self.status.battery_level = level.min(5);
        self.status.battery_voltage = voltage;
        self.status.battery_charging = charging;
    }

    pub fn set_usb_plugged(&mut self, plugged: bool) {
        self.status.usb_plugged = plugged;
    }

    /// Authorization level: 0 official, 1 third-party apps installed, 2 third-party userland.
    pub fn set_clearance_level(&mut self, level: u32) {
        self.status.clearance_level = level;
    }

    /// Build flags returned by system call 56.
    pub fn set_compilation_flags(&mut self, flags: u16) {
        self.status.compilation_flags = flags;
    }

    pub fn set_bootloader_crc(&mut self, crc: u32) {
        self.status.bootloader_crc = crc;
    }

    /// Type of the last restart: 0 hardware, 1 software.
    pub fn set_last_reset_type(&mut self, kind: u8) {
        self.status.last_reset_type = kind;
    }

    /// Exam mode: external apps are hidden and cannot be launched.
    /// (Only the effect is reproduced; the exam bytes in flash are not written.)
    pub fn set_exam_mode(&mut self, on: bool) {
        self.device.exam_mode = on;
    }

    pub fn exam_mode(&self) -> bool {
        self.device.exam_mode
    }
}
