//! GDB server: a debugger (GDB, LLDB, VS Code...) connects over TCP as to an ST-Link probe and drives an emulated device, through the
//! session's JSON commands: a [`Session`] or any other [`Debuggee`].
//!
//! The protocol is the "GDB Remote Serial Protocol": `$data#checksum` packets. The supported subset is enough to set
//! breakpoints and watchpoints, step, read and write registers and memory, and resume or interrupt execution.
//!
//! Everything goes through the session's JSON commands (`run`, `step`, `break`, `watch`, `cpu`, `memory_read`...): the debugger sees
//! exactly what the web interface sees, with no second execution path to maintain.

mod arch;
mod packets;
mod target;

pub use target::serve_connection;

use crate::session::Session;

/// What the GDB server drives: something that answers session JSON commands, one line per command.
pub trait Debuggee {
    /// Runs a command (one JSON line) and returns the response (one JSON line).
    fn exchange(&mut self, request: &str) -> String;
}

impl Debuggee for Session {
    fn exchange(&mut self, request: &str) -> String {
        self.handle_line(request)
    }
}
