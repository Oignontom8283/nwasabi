//! The emulator's errors.

use thiserror::Error;

use crate::device::DeviceError;
use crate::link::LinkError;

/// What can fail while preparing the application.
#[derive(Debug, Error)]
pub enum EmulatorError {
    #[error("linking: {0}")]
    Link(#[from] LinkError),
    #[error(transparent)]
    Device(#[from] DeviceError),
    /// No application is installed.
    #[error("no application installed")]
    NoApp,
    /// Exam mode hides the external applications.
    #[error("exam mode: external applications are hidden")]
    ExamMode,
    /// Bytes to place in flash cannot be placed (see [`Emulator::install_flash`](super::Emulator::install_flash)).
    #[error("flash: {0}")]
    Flash(String),
}
