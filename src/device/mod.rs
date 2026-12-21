//! The emulated device: its memory, as the OS leaves it, and the applications installed on it.
//!
//! nwasabi does not run Epsilon; it builds what Epsilon would leave in memory once
//! booted (headers, empty file system, userland tables) so that applications
//! that look at memory find what they expect.

mod apps;
mod fabric;
mod map;

pub use apps::{AppEntry, list_apps};
pub use fabric::{EXIT_STUB_OFFSET, FCC_ID_OFFSET, FCC_ID_SIZE, write_structures};
pub use map::build_memory;

use thiserror::Error;

use crate::link::{LayoutParams, LinkedApp};
use crate::memory::{Memory, MemoryError};
use crate::profile::{EXTERNAL_APP_SECTOR, FirmwareProfile, ProfileError};

/// Settings for building a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeviceOptions {
    /// Initial value of the RAM (0 by default). On a real device, the RAM contains what
    /// previous programs left in it; some variables are never zeroed.
    pub ram_fill: u8,
}

/// What can fail when building or modifying the device.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DeviceError {
    /// The firmware profile is inconsistent.
    #[error("inconsistent firmware profile{}", joined(.0))]
    Profile(Vec<ProfileError>),
    #[error(transparent)]
    Memory(#[from] MemoryError),
    /// The application was not linked for the location where it would be installed.
    #[error("the application is linked for {found:#x} but the next free location is {expected:#x}")]
    WrongPlace { expected: u32, found: u32 },
    /// Not enough room in the applications area.
    #[error("{needed} bytes are needed and only {available} are left for applications")]
    NoRoom { needed: u32, available: u32 },
}

/// The errors of a profile, each preceded by `; ` (to append them to the message of a [`DeviceError`]).
fn joined(errors: &[ProfileError]) -> String {
    errors.iter().map(|e| format!("; {e}")).collect()
}

/// A device: memory, profile and next free location for an application.
pub struct DeviceImage {
    pub memory: Memory,
    pub profile: FirmwareProfile,
    /// Exam mode: the device hides external applications.
    pub exam_mode: bool,
    /// Next location where the flashing tool would write an application.
    next_app: u32,
}

impl DeviceImage {
    /// Builds the device described by `profile` with the default settings.
    pub fn new(profile: FirmwareProfile) -> Result<Self, DeviceError> {
        Self::with_options(profile, DeviceOptions::default())
    }

    pub fn with_options(
        profile: FirmwareProfile,
        options: DeviceOptions,
    ) -> Result<Self, DeviceError> {
        profile.validate().map_err(DeviceError::Profile)?;
        let mut memory = build_memory(&profile, options.ram_fill)?;
        write_structures(&mut memory, &profile)?;
        let next_app = profile.active().apps_flash.0;
        Ok(Self {
            memory,
            profile,
            exam_mode: false,
            next_app,
        })
    }

    /// Address where the next installed application will be written.
    pub fn next_app_address(&self) -> u32 {
        self.next_app
    }

    /// Areas to give the linker for an application that will be installed next.
    pub fn app_layout(&self) -> LayoutParams {
        let (_, end) = self.profile.active().apps_flash;
        LayoutParams {
            flash_start: self.next_app,
            flash_length: end.saturating_sub(self.next_app),
            ram_start: self.profile.apps_ram.0,
            ram_length: self.profile.apps_ram_len(),
            trampoline_address: self.profile.trampoline_address(),
        }
    }

    /// Writes an application to flash, as the flashing tool would: after the
    /// previous ones, padded with 0xFF up to the end of its last sector.
    ///
    /// The application must have been linked with [`DeviceImage::app_layout`].
    pub fn install(&mut self, app: &LinkedApp) -> Result<u32, DeviceError> {
        if app.flash_start != self.next_app {
            return Err(DeviceError::WrongPlace {
                expected: self.next_app,
                found: app.flash_start,
            });
        }
        let (_, end) = self.profile.active().apps_flash;
        let available = end - self.next_app;
        if app.flash.len() as u32 > available {
            return Err(DeviceError::NoRoom {
                needed: app.flash.len() as u32,
                available,
            });
        }
        let address = self.next_app;
        self.memory.write_bytes(address, &app.flash)?;
        // Padding up to the next sector, without leaving the area.
        let padded = app.installed_size().min(end - address);
        self.memory.fill(
            address + app.flash.len() as u32,
            padded - app.flash.len() as u32,
            0xff,
        )?;
        self.next_app = address + app.installed_size();
        debug_assert_eq!(self.next_app % EXTERNAL_APP_SECTOR, 0);
        Ok(address)
    }

    /// Modifies the profile and rewrites in memory the structures that depend on it (headers, device
    /// name, FCC...), as a new firmware version would. Applications and
    /// files are not touched (if the applications area changes, the next one is installed
    /// at the start of the new one). If the new profile is inconsistent, nothing is changed.
    pub fn update_profile(
        &mut self,
        change: impl FnOnce(&mut FirmwareProfile),
    ) -> Result<(), DeviceError> {
        let mut profile = self.profile.clone();
        change(&mut profile);
        profile.validate().map_err(DeviceError::Profile)?;
        write_structures(&mut self.memory, &profile)?;
        // Another area for applications (other active slot): the next one is installed at its start.
        let (old, new) = (
            self.profile.active().apps_flash,
            profile.active().apps_flash,
        );
        if new != old {
            self.next_app = new.0;
        }
        self.profile = profile;
        Ok(())
    }

    /// Erases the external applications area (like "delete all applications").
    pub fn erase_apps(&mut self) -> Result<(), DeviceError> {
        let (start, end) = self.profile.active().apps_flash;
        self.memory.fill(start, end - start, 0xff)?;
        self.next_app = start;
        Ok(())
    }

    /// The installed applications, read back from memory (outside exam mode).
    pub fn apps(&mut self) -> Vec<AppEntry> {
        let (start, end) = self.profile.active().apps_flash;
        list_apps(&mut self.memory, start, end, self.exam_mode)
    }
}
