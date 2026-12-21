//! The device lifecycle: creation, loading an application, launch, saved state, flash data.

use super::{Reply, Session, config_of, model_of, profile_of, text, views, with_speed};
use crate::emulator::Emulator;
use crate::formats::nds;
use crate::formats::nfd;
use crate::json;
use crate::json::Value;
use crate::json::ValueExt;

impl Session {
    pub(super) fn new_device(&mut self, req: &Value) -> Reply {
        let model = model_of(req.get("model").and_then(Value::as_str).unwrap_or("n0110"))?;
        let profile = profile_of(req, model)?;
        let emu = Emulator::with_profile(profile, config_of(req)?).map_err(|e| e.to_string())?;
        let reply = with_speed(Value::object().with("model", model.name()), &emu.kernel);
        self.firmware = req
            .get("firmware")
            .and_then(Value::as_str)
            .unwrap_or("24")
            .to_owned();
        self.emu = Some(emu);
        self.frames = 0;
        Ok(reply)
    }

    pub(super) fn load(&mut self, req: &Value) -> Reply {
        let nwa = json::base64_decode(text(req, "nwa")?).ok_or("invalid base64")?;
        let data = match req.get("data").and_then(Value::as_str) {
            Some(d) => Some(json::base64_decode(d).ok_or("invalid base64 (data)")?),
            None => None,
        };
        let model = model_of(req.get("model").and_then(Value::as_str).unwrap_or("n0110"))?;
        let mut profile = profile_of(req, model)?;
        // Bytes to place in flash (`.nfd`), checked before building the device.
        let flash = match req.get("nfd") {
            Some(doc) => {
                if let Some(slot) = nfd::active_slot(doc)? {
                    profile.active_slot = slot;
                }
                nfd::parse(doc)?
            }
            None => Vec::new(),
        };
        let mut emu =
            Emulator::with_profile(profile, config_of(req)?).map_err(|e| e.to_string())?;
        // Placed before the application, they are checked against it when it is installed.
        emu.install_flash(flash).map_err(|e| e.to_string())?;
        emu.install_nwa(&nwa, data.as_deref())
            .map_err(|e| e.to_string())?;
        let info = views::app(emu.app().expect("application installed"));
        let reply = with_speed(
            Value::object()
                .with("model", model.name())
                .with("app", info),
            &emu.kernel,
        );
        self.firmware = req
            .get("firmware")
            .and_then(Value::as_str)
            .unwrap_or("24")
            .to_owned();
        self.emu = Some(emu);
        self.frames = 0;
        Ok(reply)
    }

    /// Saves the device state (`.nds` format). `parts` (a list among `app`, `memory`, `fs`, `state`)
    /// chooses what is kept; by default, everything.
    pub(super) fn dump(&mut self, req: &Value) -> Reply {
        let parts = match req.get("parts") {
            None => nds::Parts::default(),
            Some(list) => {
                let list = list.as_array().ok_or("`parts`: a list is expected")?;
                let mut parts = nds::Parts {
                    app: false,
                    memory: false,
                    fs: false,
                    state: false,
                };
                for part in list {
                    match part.as_str() {
                        Some("app") => parts.app = true,
                        Some("memory") => parts.memory = true,
                        Some("fs") => parts.fs = true,
                        Some("state") => parts.state = true,
                        _ => return Err("`parts`: app, memory, fs or state".to_owned()),
                    }
                }
                parts
            }
        };
        let firmware = self.firmware().to_owned();
        let doc = nds::dump(self.emu()?, &firmware, parts)?;
        Ok(Value::object().with("nds", doc))
    }

    /// Replaces the device with the state of a `.nds` document. Without a `.nwa` in the document, the one of the current
    /// device is kept.
    pub(super) fn restore(&mut self, req: &Value) -> Reply {
        let doc = req.get("nds").ok_or("missing field `nds` (document)")?;
        let current = self.emu.as_mut().map(nds::current);
        let restored = nds::restore(doc, current.as_ref())?;
        let reply = with_speed(
            Value::object()
                .with("model", restored.emulator.device.profile.model.name())
                .with("firmware", restored.firmware.as_str())
                .with("frames", restored.emulator.kernel.frames)
                .with(
                    "parts",
                    restored
                        .parts
                        .iter()
                        .map(|p| Value::from(*p))
                        .collect::<Vec<_>>(),
                ),
            &restored.emulator.kernel,
        );
        let reply = match restored.emulator.app() {
            Some(app) => reply.with("app", views::app(app)),
            None => reply,
        };
        self.frames = restored.emulator.kernel.frames;
        self.firmware = restored.firmware;
        self.emu = Some(restored.emulator);
        Ok(reply)
    }

    pub(super) fn firmware(&self) -> &str {
        if self.firmware.is_empty() {
            "24"
        } else {
            &self.firmware
        }
    }

    pub(super) fn time_ms(&mut self) -> Result<u64, String> {
        let emu = self.emu()?;
        Ok(emu.time_us() / 1000)
    }

    /// The `launch` command.
    pub(super) fn launch(&mut self) -> Reply {
        let emu = self.emu()?;
        emu.launch().map_err(|e| e.to_string())?;
        Ok(Value::object())
    }

    /// The `flash_load` command.
    pub(super) fn flash_load(&mut self, req: &Value) -> Reply {
        let doc = req.get("nfd").ok_or("missing field `nfd` (document)")?;
        let segments = nfd::parse(doc)?;
        let count = segments.len();
        self.emu()?
            .install_flash(segments)
            .map_err(|e| e.to_string())?;
        Ok(Value::object().with("segments", count))
    }

    /// The `flash_export` command.
    pub(super) fn flash_export(&mut self) -> Reply {
        let doc = nfd::export(self.emu()?.flash_segments());
        Ok(Value::object().with("nfd", doc))
    }
}
