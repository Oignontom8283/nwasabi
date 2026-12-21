//! nwasabi — emulation core for external apps (`.nwa` files) of NumWorks calculators.
//!
//! The core is a pure library: no threads, no system clock, no input/output.
//! The host (a command-line tool, a web page...) gives it the inputs and reads its outputs.
//!
//! The [`cpu`] module is self-contained (it never uses the rest of this crate) so that it can
//! be moved later into a separate crate.

// The core has no `unsafe` code, except the few functions that exchange data with JavaScript in the
// `wasm` module (feature of the same name): the memory of a WebAssembly module is only shared through pointers.
#![cfg_attr(not(feature = "wasm"), forbid(unsafe_code))]
#![cfg_attr(feature = "wasm", deny(unsafe_code))]

pub mod checksum;
pub mod cpu;
pub mod debuginfo;
pub mod device;
pub mod elf;
pub mod emulator;
pub mod formats;
#[cfg(not(target_arch = "wasm32"))]
pub mod gdb;
pub mod inspect;
pub mod json;
pub mod kernel;
pub mod keymap;
pub mod link;
pub mod memory;
pub mod profile;
pub mod scb;
pub mod session;
pub mod settings;
pub mod storage;
pub mod structures;
pub mod symbols;
#[cfg(feature = "wasm")]
pub mod wasm;
