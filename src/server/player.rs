//! Server-side emulation: the same loop as the page's player (`packages/js/src/player.ts`) and its Worker
//! (`web/src/emulator.worker.ts`), run natively by the server. The page then only shows the screen and sends its
//! commands (see `remote.rs`): the emulation keeps its pace even when the tab is hidden, and a debugger talks to it
//! directly.
//!
//! The logic is a faithful copy of the JavaScript one, field names included, so that the page sees the same state.

use std::collections::BTreeSet;
use std::time::Instant;

use nwasabi::json::{self, Value, ValueExt};
use nwasabi::session::Session;
use serde::Serialize;
use serde_json::json;

/// Length of a calculator frame (60 Hz), in milliseconds.
pub const FRAME_MS: f64 = 1000.0 / 60.0;
/// Guard against a very late frame.
const MAX_ELAPSED_MS: f64 = 250.0;
/// Guard: most runs in one frame.
const MAX_RUNS_PER_TICK: u32 = 1000;
/// Most real time spent emulating per frame. The rest of the frame leaves the device to the pages and the debugger, which
/// wait for it: without that gap, an app that computes without pause would hold it all the time.
const MAX_WALL_MS: f64 = 12.0;
/// Most instructions per run, as in the Worker.
const SLICE: u64 = 100_000;
/// Starting frequency of the `custom` speed, in MHz (the N0110's).
const DEFAULT_CUSTOM_MHZ: u32 = 192;

/// What the page reads, with the names of `PlayerState` (packages/js/src/player.ts) plus the Worker's speed measures.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    loaded: bool,
    running: bool,
    model: String,
    firmware: String,
    speed: String,
    custom_mhz: u32,
    limit_mhz: Option<f64>,
    app_name: String,
    stop: Option<Value>,
    frames: u64,
    instructions: u64,
    error: String,
    stdout: String,
    time_ms: f64,
    needs_data: bool,
    revision: u64,
    cap_hits: u64,
    mips: f64,
    slow: bool,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            loaded: false,
            running: false,
            model: "n0110".into(),
            firmware: "24".into(),
            speed: "model".into(),
            custom_mhz: DEFAULT_CUSTOM_MHZ,
            limit_mhz: None,
            app_name: String::new(),
            stop: None,
            frames: 0,
            instructions: 0,
            error: String::new(),
            stdout: String::new(),
            time_ms: 0.0,
            needs_data: false,
            revision: 0,
            cap_hits: 0,
            mips: 0.0,
            slow: false,
        }
    }
}

/// Session commands that change the breakpoints: they are noted, to put them back in every new device.
const BREAK_COMMANDS: [&str; 5] = [
    "break",
    "unbreak",
    "break_line",
    "unbreak_line",
    "break_function",
];

/// The emulated device and the loop that gives it time.
pub struct Player {
    pub session: Session,
    pub state: PlayerState,
    nwa: Option<Vec<u8>>,
    data: Option<Vec<u8>>,
    flash: Option<Value>,
    pressed: BTreeSet<String>,
    sampled: BTreeSet<String>,
    deferred: BTreeSet<String>,
    /// When the last frame was given, while running.
    last: Instant,
    ticks: u64,
    /// The calculator files carried from one device to the next, and those kept by the page (for the first device).
    carried: Option<Value>,
    kept: Option<Value>,
    kept_applied: bool,
    /// The breakpoints follow the same app from one device to the next.
    breakpoints: Vec<Value>,
    breakpoints_app: String,
    /// Speed measure: instructions per real second, every half second.
    stats_at: Option<Instant>,
    stats_instructions: u64,
    stats_hits: u64,
    /// Changes with every new device (a load, a restart, a model change, a restored state): the code is no longer at the
    /// same addresses, so a debugger session and an exported ELF from before are out of date.
    pub generation: u64,
}

impl Player {
    pub fn new() -> Self {
        let mut player = Self {
            session: Session::new(),
            state: PlayerState::default(),
            nwa: None,
            data: None,
            flash: None,
            pressed: BTreeSet::new(),
            sampled: BTreeSet::new(),
            deferred: BTreeSet::new(),
            last: Instant::now(),
            ticks: 0,
            carried: None,
            kept: None,
            kept_applied: false,
            breakpoints: Vec::new(),
            breakpoints_app: String::new(),
            stats_at: None,
            stats_instructions: 0,
            stats_hits: 0,
            generation: 0,
        };
        player.new_device();
        player
    }

    /// A session request; an error is kept in `state.error`.
    pub fn call(&mut self, request: Value) -> Value {
        let reply = self.session.handle(&request);
        if !ok(&reply) {
            self.state.error = reply
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("unknown error")
                .to_owned();
        }
        reply
    }

    /// A request from the page (`quiet`: an error is not shown, for the views' periodic reads).
    pub fn request(&mut self, request: Value, quiet: bool) -> Value {
        let cmd = request
            .get("cmd")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let reply = if quiet {
            self.session.handle(&request)
        } else {
            self.call(request)
        };
        if BREAK_COMMANDS.contains(&cmd.as_str()) {
            self.note_breakpoints();
        }
        reply
    }

    fn speed_fields(&self, mut request: Value) -> Value {
        request.set("speed", self.state.speed.clone());
        request.set("mhz", self.state.custom_mhz);
        request
    }

    fn read_speed(&mut self, reply: &Value) {
        if let Some(limit) = reply.get("limit_mhz").filter(|_| ok(reply)) {
            self.state.limit_mhz = limit.as_f64();
        }
    }

    fn new_device(&mut self) {
        let request = self.speed_fields(json!({
            "cmd": "new", "model": self.state.model, "firmware": self.state.firmware, "clock": "host",
        }));
        let reply = self.session.handle(&request);
        self.read_speed(&reply);
    }

    pub fn set_speed(&mut self, speed: &str) {
        let previous = std::mem::replace(&mut self.state.speed, speed.to_owned());
        if !self.push_speed() {
            self.state.speed = previous;
        }
    }

    pub fn set_custom_mhz(&mut self, mhz: u32) {
        let previous = std::mem::replace(&mut self.state.custom_mhz, mhz);
        if !self.push_speed() {
            self.state.custom_mhz = previous;
        }
    }

    fn push_speed(&mut self) -> bool {
        let request = self.speed_fields(json!({ "cmd": "speed" }));
        let reply = self.call(request);
        self.read_speed(&reply);
        ok(&reply)
    }

    pub fn bump(&mut self) {
        self.state.revision += 1;
    }

    fn time(&mut self) -> f64 {
        let reply = self.session.handle(&json!({ "cmd": "time" }));
        match reply.get("time_us").and_then(Value::as_f64) {
            Some(us) if ok(&reply) => us / 1000.0,
            _ => self.state.time_ms,
        }
    }

    /// Loads an app (with its external data and flash bytes) and starts it.
    pub fn load(
        &mut self,
        nwa: Vec<u8>,
        name: &str,
        data: Option<Vec<u8>>,
        flash: Option<Value>,
    ) -> bool {
        if name != self.breakpoints_app {
            self.breakpoints.clear(); // another app: its breakpoints are not those of the previous one
        }
        self.breakpoints_app = name.to_owned();
        self.nwa = Some(nwa);
        self.data = data;
        self.flash = flash;
        self.state.app_name = name.to_owned();
        self.restart()
    }

    /// Starts the loaded app again from the beginning.
    pub fn restart(&mut self) -> bool {
        let Some(nwa) = self.nwa.clone() else {
            return false;
        };
        self.carry_files();
        self.stop();
        self.state.error.clear();
        self.state.stdout.clear();
        self.state.frames = 0;
        self.state.time_ms = 0.0;
        self.clear_keys();
        let mut request = self.speed_fields(json!({
            "cmd": "load", "model": self.state.model, "firmware": self.state.firmware, "clock": "host",
            "nwa": json::base64_encode(&nwa),
        }));
        if let Some(data) = &self.data {
            request.set("data", json::base64_encode(data));
        }
        if let Some(flash) = &self.flash {
            request.set("nfd", flash.clone());
        }
        self.state.needs_data = false;
        let reply = self.call(request);
        let error = reply.get("error").and_then(Value::as_str).unwrap_or("");
        if !ok(&reply)
            && self.data.is_none()
            && (error.contains("données externes") || error.contains("external"))
        {
            // The app asks for external data: wait for it (see `run_without_data`).
            self.state.error.clear();
            self.state.needs_data = true;
            self.state.loaded = false;
            self.after_new_device();
            self.bump();
            return false;
        }
        self.state.loaded = ok(&reply);
        self.read_speed(&reply);
        self.after_new_device();
        self.bump();
        if self.state.loaded {
            self.start();
        }
        self.state.loaded
    }

    /// Runs an app that asks for external data with an empty set.
    pub fn run_without_data(&mut self) -> bool {
        let Some(nwa) = self.nwa.clone() else {
            return false;
        };
        let (name, flash) = (self.state.app_name.clone(), self.flash.clone());
        self.load(nwa, &name, Some(Vec::new()), flash)
    }

    /// Changes the model (and firmware); starts the loaded app again, if any.
    pub fn change_model(&mut self, model: &str, firmware: Option<&str>) {
        self.state.model = model.to_owned();
        if let Some(firmware) = firmware {
            self.state.firmware = firmware.to_owned();
        }
        if self.nwa.is_some() {
            self.restart();
        } else {
            self.carry_files();
            self.new_device();
            self.after_new_device();
            self.bump();
        }
    }

    /// The parts of a state document that can be saved.
    const DUMP_PARTS: [&str; 4] = ["app", "memory", "fs", "state"];

    /// Saves the device state (a `.nds` document); the emulation must be paused.
    pub fn dump(&mut self, parts: Option<Vec<String>>) -> Value {
        if !self.state.loaded {
            return Value::Null;
        }
        if self.state.running {
            self.state.error = "pause required to save the state".into();
            return Value::Null;
        }
        let parts =
            parts.unwrap_or_else(|| Self::DUMP_PARTS.iter().map(|p| (*p).to_owned()).collect());
        let reply = self.call(json!({ "cmd": "dump", "parts": parts }));
        if !ok(&reply) {
            return Value::Null;
        }
        let mut document = reply.get("nds").cloned().unwrap_or(Value::Null);
        // The file name is the one the host knows, not the core: it is added (informative field).
        if let Some(app) = document
            .get_mut("app")
            .filter(|a| a.is_object() && !self.state.app_name.is_empty())
        {
            app.set("file_name", self.state.app_name.clone());
        }
        document
    }

    /// Replaces the device with a `.nds` document; the emulation stays paused.
    /// The files come from the document, as in the Worker: nothing is carried.
    pub fn restore(&mut self, document: Value) -> bool {
        self.stop();
        let reply = self.call(json!({ "cmd": "restore", "nds": document }));
        if !ok(&reply) {
            return false;
        }
        let app = document.get("app");
        if let Some(nwa) = app
            .and_then(|a| a.get("nwa"))
            .and_then(Value::as_str)
            .and_then(json::base64_decode)
        {
            self.nwa = Some(nwa);
            self.data = app
                .and_then(|a| a.get("data"))
                .and_then(Value::as_str)
                .and_then(json::base64_decode);
            self.flash = app.and_then(|a| a.get("flash")).cloned();
        }
        let name = app
            .and_then(|a| a.get("file_name"))
            .or_else(|| reply.get("app").and_then(|a| a.get("name")))
            .and_then(Value::as_str);
        if let Some(name) = name {
            self.state.app_name = name.to_owned();
        }
        if let Some(model) = reply.get("model").and_then(Value::as_str) {
            self.state.model = model.to_lowercase();
        }
        if let Some(firmware) = reply.get("firmware").and_then(Value::as_str) {
            self.state.firmware = firmware.to_owned();
        }
        if let Some(speed) = reply.get("speed").and_then(Value::as_str) {
            self.state.speed = speed.to_owned();
        }
        if let Some(mhz) = reply.get("mhz").and_then(Value::as_u64) {
            self.state.custom_mhz = u32::try_from(mhz).unwrap_or(DEFAULT_CUSTOM_MHZ);
        }
        self.read_speed(&reply);
        self.state.error.clear();
        self.state.loaded = true;
        self.state.stop = None;
        self.state.frames = reply.get("frames").and_then(Value::as_u64).unwrap_or(0);
        self.state.time_ms = self.time();
        self.read_stdout();
        self.clear_keys();
        self.generation += 1;
        self.bump();
        true
    }

    /// Advances one frame while paused.
    pub fn step_frame(&mut self) -> bool {
        if !self.state.loaded || self.state.running {
            return false;
        }
        let mut budget = FRAME_MS;
        for _ in 0..64 {
            let reply = self.call(json!({ "cmd": "run", "instructions": SLICE, "frames": 1 }));
            if !ok(&reply) {
                return false;
            }
            let stop = self.after_run(&reply);
            if kind(&stop) == "sleep" {
                let step = stop_ms(&stop).min(budget);
                self.advance(step);
                budget -= step;
                if budget > 0.0 {
                    continue;
                }
            }
            if kind(&stop) != "budget" {
                break;
            }
        }
        self.advance(budget);
        self.state.time_ms = self.time();
        self.bump();
        true
    }

    pub fn start(&mut self) {
        if !self.state.loaded || self.state.running {
            return;
        }
        self.state.running = true;
        self.last = Instant::now();
    }

    pub fn stop(&mut self) {
        self.state.running = false;
    }

    /// Is a frame due now (the loop calls `tick` then)?
    pub fn due(&self, now: Instant) -> bool {
        self.state.running && ms(now - self.last) >= FRAME_MS - 1.0
    }

    fn advance(&mut self, ms: f64) {
        if ms > 0.0 {
            self.call(json!({ "cmd": "advance", "us": (ms * 1000.0).round() as u64 }));
        }
    }

    /// After a `run`: the keys read by the app, the released ones, the counters. Returns the stop.
    fn after_run(&mut self, reply: &Value) -> Value {
        self.sampled.extend(self.pressed.iter().cloned());
        for name in std::mem::take(&mut self.deferred) {
            self.release(&name);
        }
        let stop = reply.get("stop").cloned().unwrap_or_else(Value::object);
        self.state.stop = Some(stop.clone());
        self.state.instructions += reply
            .get("instructions")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        self.state.frames += reply.get("frames").and_then(Value::as_u64).unwrap_or(0);
        stop
    }

    /// One frame: the app only sees the real time elapsed since the last one, never more (see `Player.tick` in player.ts).
    pub fn tick(&mut self, now: Instant) {
        if !self.state.running {
            return;
        }
        let mut budget = ms(now - self.last).clamp(0.0, MAX_ELAPSED_MS);
        self.last = now;
        let mhz = self.state.limit_mhz;
        let wall_start = Instant::now();
        for _ in 0..MAX_RUNS_PER_TICK {
            if !self.state.running {
                break;
            }
            let room = mhz.map_or(f64::INFINITY, |mhz| (mhz * budget * 1000.0).floor());
            if room < 1.0 {
                self.advance(budget);
                break;
            }
            let instructions = if room.is_finite() {
                (room as u64).min(SLICE)
            } else {
                SLICE
            };
            let reply =
                self.call(json!({ "cmd": "run", "instructions": instructions, "frames": 1 }));
            if !ok(&reply) {
                self.stop();
                return;
            }
            let executed = reply
                .get("instructions")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let stop = self.after_run(&reply);
            if let Some(mhz) = mhz.filter(|_| executed > 0) {
                let spent = budget.min(executed as f64 / (mhz * 1000.0));
                self.advance(spent);
                budget -= spent;
            }
            if kind(&stop) == "sleep" {
                let step = stop_ms(&stop).min(budget);
                self.advance(step);
                budget -= step;
                if budget > 0.0 {
                    continue;
                }
                break;
            }
            if kind(&stop) == "budget"
                && (mhz.is_none() || budget > 0.0)
                && ms(wall_start.elapsed()) < MAX_WALL_MS
            {
                continue;
            }
            if kind(&stop) == "budget" && mhz.is_some() && budget > 0.0 {
                self.state.cap_hits += 1;
            }
            self.advance(budget);
            if !["frame", "wait_event", "budget"].contains(&kind(&stop)) {
                self.state.running = false; // end, fault, watchpoint, Home…
            }
            break;
        }
        self.state.time_ms = self.time();
        self.ticks += 1;
        if self.ticks.is_multiple_of(10) || !self.state.running {
            self.read_stdout();
        }
        if !self.state.running {
            self.bump();
        }
    }

    fn read_stdout(&mut self) {
        let reply = self.session.handle(&json!({ "cmd": "stdout" }));
        if let Some(text) = reply.get("text").and_then(Value::as_str) {
            self.state.stdout = text.to_owned();
        }
    }

    fn release(&mut self, name: &str) {
        self.pressed.remove(name);
        self.sampled.remove(name);
        self.call(json!({ "cmd": "key", "key": name, "action": "release" }));
    }

    fn clear_keys(&mut self) {
        self.pressed.clear();
        self.sampled.clear();
        self.deferred.clear();
    }

    /// Presses (`down`) or releases a key; a press shorter than a frame lasts until the next frame.
    pub fn key(&mut self, name: &str, down: bool) {
        if !self.state.loaded || down == self.pressed.contains(name) {
            return;
        }
        if down {
            self.pressed.insert(name.to_owned());
            self.deferred.remove(name);
            self.call(json!({ "cmd": "key", "key": name, "action": "press" }));
            if !self.state.running {
                self.start();
            }
        } else if self.sampled.contains(name) {
            self.release(name);
        } else {
            self.deferred.insert(name.to_owned());
        }
    }

    /// The files kept by the page (in the browser), for the first device.
    pub fn set_kept(&mut self, document: Value) {
        self.kept = (!document.is_null()).then_some(document);
        // The first time, the kept files go into the device already there; later, changing the setting must not overwrite
        // the files of the current device with an older copy.
        if !self.kept_applied {
            self.restore_files();
        }
        self.kept_applied = true;
    }

    /// Notes the files of the current device, before a new device replaces it.
    fn carry_files(&mut self) {
        let exported = self.session.handle(&json!({ "cmd": "fs_export" }));
        if ok(&exported) {
            self.carried = exported.get("nfs").cloned();
        }
    }

    fn restore_files(&mut self) {
        if let Some(document) = self.carried.clone().or_else(|| self.kept.clone()) {
            self.session
                .handle(&json!({ "cmd": "fs_import", "nfs": document, "replace": true }));
        }
    }

    fn note_breakpoints(&mut self) {
        let reply = self.session.handle(&json!({ "cmd": "breaks" }));
        if ok(&reply) {
            self.breakpoints = reply
                .get("details")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
        }
    }

    /// In every new device: the carried files and the known breakpoints, before the first instruction.
    fn after_new_device(&mut self) {
        self.generation += 1;
        self.restore_files();
        for b in self.breakpoints.clone() {
            let condition = b.get("condition").cloned().unwrap_or(Value::Null);
            self.session.handle(
                &json!({ "cmd": "break", "address": b.get("address"), "condition": condition }),
            );
        }
    }

    /// The state to send to the page, with the speed measured every half second.
    pub fn snapshot(&mut self) -> Value {
        let now = Instant::now();
        if self.stats_at.is_none_or(|at| ms(now - at) >= 500.0) {
            let running = self.state.running;
            if let Some(at) = self.stats_at.filter(|_| running) {
                let per_ms = (self.state.instructions
                    - self.stats_instructions.min(self.state.instructions))
                    as f64
                    / ms(now - at);
                self.state.mips = (per_ms / 100.0).round() / 10.0;
            } else {
                self.state.mips = 0.0;
            }
            self.state.slow = running && self.state.cap_hits != self.stats_hits;
            self.stats_at = Some(now);
            self.stats_instructions = self.state.instructions;
            self.stats_hits = self.state.cap_hits;
        }
        serde_json::to_value(&self.state).unwrap_or(Value::Null)
    }

    pub fn state_error(&self) -> &str {
        &self.state.error
    }

    pub fn state_needs_data(&self) -> bool {
        self.state.needs_data
    }

    /// The screen in RGB565, if there is a device.
    pub fn framebuffer(&self) -> Option<&[u16]> {
        self.session.framebuffer()
    }
}

fn ok(reply: &Value) -> bool {
    reply.get("ok").and_then(Value::as_bool) == Some(true)
}

fn kind(stop: &Value) -> &str {
    stop.get("kind").and_then(Value::as_str).unwrap_or("")
}

fn stop_ms(stop: &Value) -> f64 {
    stop.get("ms").and_then(Value::as_f64).unwrap_or(0.0)
}

fn ms(duration: std::time::Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const KEYS: &[u8] = include_bytes!("../../tests/apps/bin/keys.nwa");

    fn loaded() -> Player {
        let mut player = Player::new();
        assert!(
            player.load(KEYS.to_vec(), "keys.nwa", None, None),
            "{}",
            player.state.error
        );
        player
    }

    #[test]
    fn a_loaded_app_runs_and_its_time_follows_real_time() {
        let mut player = loaded();
        assert!(player.state.running);
        let start = player.last;
        for frame in 1..=6 {
            player.tick(start + Duration::from_secs_f64(FRAME_MS * f64::from(frame) / 1000.0));
        }
        // Six frames: 100 ms for the app, never more.
        assert!(
            (player.state.time_ms - 100.0).abs() < 1.0,
            "{}",
            player.state.time_ms
        );
        assert!(player.state.instructions > 0);
    }

    #[test]
    fn breakpoints_follow_the_app_across_a_restart_but_not_to_another_app() {
        let mut player = loaded();
        let pc = player.session.handle(&json!({ "cmd": "cpu" }))["pc"]
            .as_u64()
            .unwrap();
        assert!(ok(
            &player.request(json!({ "cmd": "break", "address": pc + 4 }), false)
        ));
        player.restart();
        let breaks = player.request(json!({ "cmd": "breaks" }), true);
        assert_eq!(breaks["details"].as_array().map(Vec::len), Some(1));
        player.load(KEYS.to_vec(), "other.nwa", None, None);
        let breaks = player.request(json!({ "cmd": "breaks" }), true);
        assert_eq!(breaks["details"].as_array().map(Vec::len), Some(0));
    }

    #[test]
    fn a_state_is_saved_only_while_paused() {
        let mut player = loaded();
        assert!(player.dump(None).is_null());
        assert!(!player.state.error.is_empty());
        player.stop();
        let document = player.dump(None);
        assert_eq!(document["app"]["file_name"], "keys.nwa");
        assert!(player.restore(document));
        assert!(!player.state.running);
    }

    #[test]
    fn a_key_shorter_than_a_frame_lasts_until_the_next_frame() {
        let mut player = loaded();
        player.key("ok", true);
        player.key("ok", false);
        assert!(
            player.deferred.contains("ok"),
            "released before the app could read it"
        );
        let next = player.last + Duration::from_secs_f64(FRAME_MS / 1000.0);
        player.tick(next);
        assert!(!player.pressed.contains("ok"));
    }
}
