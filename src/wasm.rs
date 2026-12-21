//! WebAssembly interface: a few `extern "C"` functions that JavaScript calls.
//!
//! The module does not need `wasm-bindgen`: the exchange goes through the module's memory.
//! JavaScript reserves a buffer (`nwasabi_alloc`), writes a JSON request in UTF-8 into it, calls
//! `nwasabi_request`, then reads the response at `nwasabi_response_ptr` for the length returned. The
//! requests and responses are those of [`Session`]. The screen is read without
//! JSON, directly in memory, with `nwasabi_framebuffer_ptr`.
//!
//! A WebAssembly module runs in a single thread only: the state is a `thread_local`.

#![allow(unsafe_code)]

use std::cell::RefCell;

use crate::session::Session;

struct State {
    session: Session,
    response: Vec<u8>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        session: Session::new(),
        response: Vec::new(),
    });
}

/// Reserves `len` bytes in the module's memory and returns their address (to be freed with
/// [`nwasabi_free`]).
#[unsafe(no_mangle)]
pub extern "C" fn nwasabi_alloc(len: usize) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len.max(1));
    let pointer = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    pointer
}

/// Frees a buffer obtained from [`nwasabi_alloc`] with the same size.
///
/// # Safety
/// `ptr` must come from `nwasabi_alloc(len)` and must not have been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nwasabi_free(ptr: *mut u8, len: usize) {
    // SAFETY: guaranteed by the caller; the reserved capacity was `len.max(1)`.
    drop(unsafe { Vec::from_raw_parts(ptr, 0, len.max(1)) });
}

/// Handles the JSON request of `len` bytes written at `ptr` and returns the length of the response.
///
/// # Safety
/// `ptr` must point to `len` readable bytes (a buffer from `nwasabi_alloc`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nwasabi_request(ptr: *const u8, len: usize) -> usize {
    // SAFETY: guaranteed by the caller.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let reply = match std::str::from_utf8(bytes) {
        Ok(line) => STATE.with(|s| s.borrow_mut().session.handle_line(line)),
        Err(_) => "{\"ok\":false,\"error\":\"request is not UTF-8\"}".to_owned(),
    };
    STATE.with(|s| {
        let mut state = s.borrow_mut();
        state.response = reply.into_bytes();
        state.response.len()
    })
}

/// Address of the last response (valid until the next request).
#[unsafe(no_mangle)]
pub extern "C" fn nwasabi_response_ptr() -> *const u8 {
    STATE.with(|s| s.borrow().response.as_ptr())
}

/// Address of the screen pixels (RGB565, `nwasabi_framebuffer_len` 16-bit values), or 0 if there
/// is no device. The address changes when a new device is created (`new`, `load`).
#[unsafe(no_mangle)]
pub extern "C" fn nwasabi_framebuffer_ptr() -> *const u16 {
    STATE.with(|s| {
        s.borrow()
            .session
            .framebuffer()
            .map_or(std::ptr::null(), <[u16]>::as_ptr)
    })
}

/// Number of screen pixels.
#[unsafe(no_mangle)]
pub extern "C" fn nwasabi_framebuffer_len() -> usize {
    (crate::kernel::display::WIDTH * crate::kernel::display::HEIGHT) as usize
}
