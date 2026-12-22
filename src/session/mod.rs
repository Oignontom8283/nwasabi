//! The session protocol: a JSON conversation with an emulated device.
//!
//! A request is an object `{"cmd": "...", ...}` (with an optional `"id"`, returned as is);
//! the response is an object `{"ok": true, ...}` or `{"ok": false, "error": "..."}`. It is the same
//! contract for the command-line tool (`nwasabi-cli session`), the server and the web page,
//! which only have to carry these objects.
//!
//! The session touches neither the disk nor the clock: files go in and out as base64
//! (or hexadecimal for memory), time is given by `advance`.
//!
//! `load` also accepts `"nfd"` (a `.nfd` document: bytes to place in flash, see `flash_load`).
//! `new` and `load` also accept `"clock"` (`"virtual"`, the default, or `"host"`).
//! `new` and `load` accept `"model"` (`n0110`, `n0115`, `n0120`) and `"firmware"` (`"24"`, the
//! default, or `"26.4.0"`).
//!
//! Commandes : `new`, `load`, `launch`, `run`, `key`, `advance`, `time`, `screen`, `stdout`, `cpu`,
//! `inspect`, `regions`, `usage`, `memory_read`, `memory_write`, `changes`, `watch`, `unwatch`,
//! `history`, `step_back`, `reverse_continue`, `history_goto`, `profile`, `backtrace`, `symbol`, `symbols`, `step`, `break`, `unbreak`, `breaks`, `cpu_set`, `disasm`, `watch_list`, `watch_hits`, `svc_stats`, `svc_log`, `fs_list`, `fs_stats`, `fs_read`, `fs_write`, `fs_remove`,
//! `fs_rename`, `flash_load`, `flash_export`, `settings_get`, `settings_set`, `help`.

mod debug;
mod device;
mod dispatch;
mod execution;
mod files;
mod help;
mod history;
mod observation;
mod settings;
mod source;
mod views;

use crate::emulator::Emulator;
use crate::json::{self, Value, ValueExt};
use crate::kernel::Key;
use crate::kernel::{ClockMode, CpuSpeed, Kernel, KernelConfig};
use crate::profile::{FirmwareProfile, Model};

/// Instructions executed per step during `run` (the reaction time to stops).
const CHUNK: u64 = 1_000_000;
/// Maximum size read or written at once in memory.
const MAX_TRANSFER: u32 = 1 << 20;

type Reply = Result<Value, String>;

/// An emulated device and what is needed to answer the commands.
#[derive(Default)]
pub struct Session {
    emu: Option<Emulator>,
    frames: u64,
    /// Firmware layout of the device (`"24"` or `"26.4.0"`), to save its state.
    firmware: String,
    /// Restore points to go back in time, when the history is started (see `history`).
    history: Option<history::History>,
}

fn text<'a>(req: &'a Value, key: &str) -> Result<&'a str, String> {
    req.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing field `{key}` (string)"))
}

fn number(req: &Value, key: &str) -> Result<u32, String> {
    req.get(key)
        .and_then(Value::as_u32)
        .ok_or_else(|| format!("missing or invalid field `{key}` (integer)"))
}

/// Number of a core register from its name (`r0` to `r12`, `sp`, `lr`, `pc`).
fn register_number(name: &str) -> Option<u8> {
    match name {
        "sp" => Some(13),
        "lr" => Some(14),
        "pc" => Some(15),
        other => other
            .strip_prefix('r')
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|&n| n <= 12),
    }
}

fn register_name(number: u8) -> String {
    match number {
        13 => "sp".to_owned(),
        14 => "lr".to_owned(),
        15 => "pc".to_owned(),
        n => format!("r{n}"),
    }
}

fn model_of(name: &str) -> Result<Model, String> {
    Model::ALL
        .into_iter()
        .find(|m| m.name().eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("unknown model: {name} (n0110, n0115 or n0120)"))
}

/// Firmware layout requested by `firmware`: `\"24\"` (surveyed devices, the default) or
/// `\"26.4.0\"` (recent official firmware: applications that guess the model from the
/// flash, like those written with eadkp, get it wrong on N0110 and N0115).
fn profile_of(req: &Value, model: Model) -> Result<FirmwareProfile, String> {
    let layout = req.get("firmware").and_then(Value::as_str).unwrap_or("24");
    FirmwareProfile::for_layout(layout, model)
        .ok_or_else(|| format!("unknown firmware: {layout} (24 or 26.4.0)"))
}

/// Maximum custom frequency accepted, in MHz (an absurd value is a typing mistake).
const MAX_CUSTOM_MHZ: u32 = 100_000;

/// Kernel settings requested by `clock`: `"virtual"` (default, deterministic) or `"host"` (time
/// only advances through the `advance` command, which the host calls with the time actually elapsed), and
/// by `speed` / `mhz` (see [`apply_speed`]).
fn config_of(req: &Value) -> Result<KernelConfig, String> {
    let clock = match req
        .get("clock")
        .and_then(Value::as_str)
        .unwrap_or("virtual")
    {
        "virtual" => ClockMode::Virtual,
        "host" => ClockMode::Host,
        other => return Err(format!("unknown clock: {other} (virtual or host)")),
    };
    let mut config = KernelConfig {
        clock,
        ..KernelConfig::default()
    };
    apply_speed(req, &mut config)?;
    Ok(config)
}

/// Applies to `config` the fields `speed` (`"model"`, `"custom"` or `"max"`) and `mhz` (the custom
/// frequency, ignored outside `"custom"` mode) of the request; an absent field changes nothing.
fn apply_speed(req: &Value, config: &mut KernelConfig) -> Result<(), String> {
    if let Some(value) = req.get("speed") {
        config.speed = match value.as_str() {
            Some("model") => CpuSpeed::Model,
            Some("custom") => CpuSpeed::Custom,
            Some("max") => CpuSpeed::Max,
            _ => return Err("unknown speed: model, custom or max".to_owned()),
        };
    }
    if req.get("mhz").is_some() {
        let mhz = number(req, "mhz")?;
        if !(1..=MAX_CUSTOM_MHZ).contains(&mhz) {
            return Err(format!("`mhz` must be between 1 and {MAX_CUSTOM_MHZ}"));
        }
        config.custom_mhz = mhz;
    }
    Ok(())
}

/// Adds the processor speed to a response: `speed` (the mode), `mhz` (the custom
/// frequency), `cpu_mhz` (the virtual time frequency) and `limit_mhz` (the one the host must
/// apply, `null` when the speed is not limited).
fn with_speed(value: Value, kernel: &Kernel) -> Value {
    let name = match kernel.config.speed {
        CpuSpeed::Model => "model",
        CpuSpeed::Custom => "custom",
        CpuSpeed::Max => "max",
    };
    value
        .with("speed", name)
        .with("mhz", kernel.config.custom_mhz)
        .with("cpu_mhz", kernel.cycles_per_us())
        .with("limit_mhz", kernel.limit_mhz())
}

fn key_of(req: &Value) -> Result<Key, String> {
    let name = text(req, "key")?;
    Key::from_name(name).ok_or_else(|| format!("unknown key: {name}"))
}

/// Body of a file given as `text` or `content` (bytes).
fn body_of(req: &Value) -> Result<Vec<u8>, String> {
    if let Some(t) = req.get("text").and_then(Value::as_str) {
        return Ok(t.as_bytes().to_vec());
    }
    let b64 = text(req, "content").map_err(|_| "`text` or `content` is required".to_owned())?;
    json::base64_decode(b64).ok_or_else(|| "invalid base64".to_owned())
}

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    fn emu(&mut self) -> Result<&mut Emulator, String> {
        self.emu
            .as_mut()
            .ok_or_else(|| "no device: use `new` or `load`".to_owned())
    }

    /// The screen pixels (RGB565, 320×240, line by line), if there is a device. Used by
    /// hosts that draw every frame without going through JSON.
    pub fn framebuffer(&self) -> Option<&[u16]> {
        self.emu.as_ref().map(|e| e.kernel.display.pixels())
    }

    /// Handles a request and returns the response.
    pub fn handle(&mut self, request: &Value) -> Value {
        let result = self.dispatch(request);
        if result.is_ok() && self.history.is_some() {
            let cmd = request.get("cmd").and_then(Value::as_str).unwrap_or("");
            let tap = cmd == "key"
                && request
                    .get("action")
                    .and_then(Value::as_str)
                    .unwrap_or("tap")
                    == "tap";
            match history::effect_of(cmd) {
                history::Effect::Input if !tap => self.history_record(request),
                history::Effect::Reset | history::Effect::Input => self.history_reset(),
                history::Effect::None | history::Effect::Forward => {}
            }
        }
        let mut reply = match result {
            Ok(v) => merged(Value::object().with("ok", true), v),
            Err(e) => Value::object().with("ok", false).with("error", e),
        };
        if let Some(id) = request.get("id") {
            reply.set("id", id.clone());
        }
        reply
    }

    /// Variant for text: one JSON line in, one JSON line out.
    pub fn handle_line(&mut self, line: &str) -> String {
        match json::parse(line) {
            Ok(request) => self.handle(&request).to_string(),
            Err(e) => Value::object()
                .with("ok", false)
                .with("error", format!("invalid JSON: {e}"))
                .to_string(),
        }
    }
}

/// Adds the keys of `other` (an object) to `base`.
fn merged(mut base: Value, other: Value) -> Value {
    if let Value::Object(entries) = other {
        for (k, v) in entries {
            base.set(&k, v);
        }
    }
    base
}
