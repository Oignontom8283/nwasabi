//! The page as a remote screen: the server runs the emulation (`player.rs`) and the page connects to it by a WebSocket
//! (`/__nwasabi/remote`), in place of its Worker. The messages are those of the Worker (`web/src/worker-protocol.ts`):
//!
//! - page → server, text: `{"id", "op": "request", "request", "quiet"}`, `{"id", "op": "player", "method", "args"}`,
//!   `{"id", "op": "kept", "document"}`; bytes travel as `{"$bytes": "<base64>"}`;
//! - server → page, text: `{"id", "result" | "error", "state"}` (the answer, with the state changed by the command), and
//!   `{"state": {…}}` (the fields that changed);
//! - server → page, binary: the screen, 320 × 240 pixels in RGB565, little-endian, each time it changes.
//!
//! Several pages can be open: they all show the same device.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use nwasabi::json::{self, Value};
use serde_json::json;
use tokio::sync::broadcast;

use crate::player::{FRAME_MS, Player};

/// Fields that change at every frame: sent ten times a second at most.
const COUNTERS: [&str; 3] = ["frames", "instructions", "timeMs"];
const COUNTERS_MS: u128 = 100;

#[derive(Clone)]
enum Event {
    State(Arc<String>),
    Screen(Arc<Vec<u8>>),
}

/// What the pages were last sent.
struct Published {
    state: serde_json::Map<String, Value>,
    screen: Vec<u16>,
    counters_at: Instant,
}

/// The device run by the server, shared by the loop, the pages and the debugger.
pub struct Remote {
    player: FairMutex<Player>,
    published: Mutex<Published>,
    events: broadcast::Sender<Event>,
    /// A debugger may drive the device (accepted from a page, or by `--gdb-accept`).
    accepted: AtomicBool,
    /// Debuggers connected.
    clients: AtomicUsize,
}

impl Remote {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            player: FairMutex::new(Player::new()),
            published: Mutex::new(Published {
                state: serde_json::Map::new(),
                screen: Vec::new(),
                counters_at: Instant::now(),
            }),
            events: broadcast::channel(64).0,
            accepted: AtomicBool::new(false),
            clients: AtomicUsize::new(0),
        })
    }

    pub fn accepted(&self) -> bool {
        self.accepted.load(Ordering::Relaxed)
    }

    pub fn set_accepted(&self, on: bool) {
        self.accepted.store(on, Ordering::Relaxed);
    }

    pub fn clients(&self) -> usize {
        self.clients.load(Ordering::Relaxed)
    }

    /// The device, in turn: the loop, each page and the debugger wait for it in the order they asked.
    pub fn lock(&self) -> FairGuard<'_, Player> {
        self.player.lock()
    }

    fn published(&self) -> MutexGuard<'_, Published> {
        self.published
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Sends the pages what changed since the last time (state fields and screen); returns the state fields sent.
    fn publish(&self, player: &mut Player, all_counters: bool) -> Value {
        let state = player.snapshot();
        let mut published = self.published();
        let counters = all_counters || published.counters_at.elapsed().as_millis() >= COUNTERS_MS;
        let mut patch = serde_json::Map::new();
        if let Value::Object(fields) = state {
            for (key, value) in fields {
                if (!counters && COUNTERS.contains(&key.as_str()))
                    || published.state.get(&key) == Some(&value)
                {
                    continue;
                }
                published.state.insert(key.clone(), value.clone());
                patch.insert(key, value);
            }
        }
        if counters && patch.keys().any(|k| COUNTERS.contains(&k.as_str())) {
            published.counters_at = Instant::now();
        }
        if let Some(pixels) = player
            .framebuffer()
            .filter(|p| *p != published.screen.as_slice())
        {
            published.screen = pixels.to_vec();
            let _ = self
                .events
                .send(Event::Screen(Arc::new(screen_bytes(pixels))));
        }
        let patch = Value::Object(patch);
        if patch.as_object().is_some_and(|p| !p.is_empty()) {
            let _ = self.events.send(Event::State(Arc::new(
                json!({ "state": patch }).to_string(),
            )));
        }
        patch
    }

    /// The loop that gives the device its time: a frame every 1/60 s while it runs. While paused, it still sends what a
    /// command (from a page or a debugger) changed.
    pub fn spawn_loop(self: &Arc<Self>) {
        let remote = Arc::clone(self);
        std::thread::spawn(move || {
            let frame = Duration::from_secs_f64(FRAME_MS / 1000.0);
            loop {
                let started = Instant::now();
                {
                    let mut player = remote.lock();
                    if player.due(started) {
                        player.tick(started);
                    }
                    remote.publish(&mut player, false);
                }
                std::thread::sleep(frame.saturating_sub(started.elapsed()));
            }
        });
    }

    /// Runs one message of a page; returns the answer.
    fn handle(&self, text: &str) -> Value {
        let message = match json::parse(text) {
            Ok(message) => message,
            Err(e) => return json!({ "error": format!("invalid JSON: {e}") }),
        };
        let id = message.get("id").cloned().unwrap_or(Value::Null);
        let mut player = self.lock();
        let result = match message.get("op").and_then(Value::as_str) {
            Some("request") => {
                let quiet = message
                    .get("quiet")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Ok(player.request(
                    message.get("request").cloned().unwrap_or(Value::Null),
                    quiet,
                ))
            }
            Some("player") => call_method(&mut player, &message),
            Some("kept") => {
                player.set_kept(message.get("document").cloned().unwrap_or(Value::Null));
                Ok(Value::Null)
            }
            _ => Err("unknown operation".to_owned()),
        };
        let state = self.publish(&mut player, true);
        match result {
            Ok(result) => json!({ "id": id, "result": result, "state": state }),
            Err(error) => json!({ "id": id, "error": error, "state": state }),
        }
    }
}

/// A method of the player, as the page calls it (`PlayerMethod` in worker-protocol.ts).
fn call_method(player: &mut Player, message: &Value) -> Result<Value, String> {
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let args = message
        .get("args")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
    let text = |i: usize| arg(i).as_str().map(str::to_owned);
    Ok(match method {
        "load" => {
            let nwa = bytes(&arg(0)).ok_or("load: missing app")?;
            let flash = Some(arg(3)).filter(|f| !f.is_null());
            json!(player.load(nwa, &text(1).unwrap_or_default(), bytes(&arg(2)), flash))
        }
        "restart" => json!(player.restart()),
        "stepFrame" => json!(player.step_frame()),
        "runWithoutData" => json!(player.run_without_data()),
        "changeModel" => {
            player.change_model(
                &text(0).ok_or("changeModel: missing model")?,
                text(1).as_deref(),
            );
            Value::Null
        }
        "setSpeed" => {
            player.set_speed(&text(0).ok_or("setSpeed: missing speed")?);
            Value::Null
        }
        "setCustomMhz" => {
            let mhz = arg(0).as_f64().ok_or("setCustomMhz: missing frequency")?;
            player.set_custom_mhz(mhz.round().clamp(0.0, f64::from(u32::MAX)) as u32);
            Value::Null
        }
        "start" => {
            player.start();
            Value::Null
        }
        "stop" => {
            player.stop();
            Value::Null
        }
        "key" => {
            player.key(
                &text(0).ok_or("key: missing key")?,
                arg(1).as_bool().unwrap_or(false),
            );
            Value::Null
        }
        "bump" => {
            player.bump();
            Value::Null
        }
        "draw" => Value::Null, // the screen is sent whenever it changes
        "dump" => {
            let parts = arg(0).as_array().map(|p| {
                p.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            });
            player.dump(parts)
        }
        "restore" => json!(player.restore(arg(0))),
        other => return Err(format!("unknown method: {other}")),
    })
}

/// Bytes sent by the page: `{"$bytes": "<base64>"}`.
fn bytes(value: &Value) -> Option<Vec<u8>> {
    value
        .get("$bytes")
        .and_then(Value::as_str)
        .and_then(json::base64_decode)
}

fn screen_bytes(pixels: &[u16]) -> Vec<u8> {
    pixels.iter().flat_map(|p| p.to_le_bytes()).collect()
}

/// `/__nwasabi/remote`: a page connects.
pub fn upgrade(remote: Arc<Remote>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| connection(socket, remote))
}

async fn connection(mut socket: WebSocket, remote: Arc<Remote>) {
    let mut events = remote.events.subscribe();
    if send_everything(&mut socket, &remote).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    let shared = Arc::clone(&remote);
                    let text = text.to_string();
                    let Ok(reply) = tokio::task::spawn_blocking(move || shared.handle(&text)).await else { break };
                    if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
                        break;
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
            event = events.recv() => {
                let sent = match event {
                    Ok(Event::State(text)) => socket.send(Message::Text(text.as_str().into())).await,
                    Ok(Event::Screen(pixels)) => socket.send(Message::Binary(pixels.as_ref().clone().into())).await,
                    // Too slow to follow: what was missed is sent again in full.
                    Err(broadcast::error::RecvError::Lagged(_)) => send_everything(&mut socket, &remote).await,
                    Err(broadcast::error::RecvError::Closed) => break,
                };
                if sent.is_err() {
                    break;
                }
            }
        }
    }
}

/// The whole state and the screen, for a page that connects (or that missed messages).
async fn send_everything(socket: &mut WebSocket, remote: &Remote) -> Result<(), axum::Error> {
    let (state, screen) = {
        let mut player = remote.lock();
        (player.snapshot(), player.framebuffer().map(screen_bytes))
    };
    socket
        .send(Message::Text(json!({ "state": state }).to_string().into()))
        .await?;
    if let Some(screen) = screen {
        socket.send(Message::Binary(screen.into())).await?;
    }
    Ok(())
}

/// Debugger commands that change what the page shows.
const CHANGES: [&str; 10] = [
    "run",
    "step",
    "step_back",
    "reverse_continue",
    "history_goto",
    "cpu_set",
    "memory_write",
    "launch",
    "key",
    "advance",
];

/// The device as a debugger sees it: the debugger drives it, so the server's own loop stops.
struct Debugged(Arc<Remote>);

impl nwasabi::gdb::Debuggee for Debugged {
    fn exchange(&mut self, request: &str) -> String {
        if !self.0.accepted() {
            return json!({ "ok": false, "error": "the emulator does not accept a debugger (enable it in the page's Debugging tab, or start the server with --gdb-accept)" }).to_string();
        }
        let mut player = self.0.lock();
        player.stop();
        let reply = player.session.handle_line(request);
        // Commands that change what the page shows (registers, memory): its views read the device again.
        let cmd = json::parse(request)
            .ok()
            .and_then(|r| r.get("cmd").and_then(Value::as_str).map(str::to_owned));
        if cmd.is_some_and(|cmd| CHANGES.contains(&cmd.as_str())) {
            player.bump();
        }
        reply
    }
}

/// The GDB server: one debugger at a time, on the device the pages show.
pub fn serve_gdb(remote: Arc<Remote>, listener: std::net::TcpListener) {
    for stream in listener.incoming().flatten() {
        remote.clients.fetch_add(1, Ordering::Relaxed);
        if let Err(e) = nwasabi::gdb::serve_connection(&mut Debugged(Arc::clone(&remote)), stream) {
            eprintln!("GDB: connection interrupted: {e}");
        }
        remote.clients.fetch_sub(1, Ordering::Relaxed);
        let mut player = remote.lock();
        player.bump(); // the views read the device again
    }
}

/// A lock taken in turn (first come, first served). The standard one lets the thread that just released it take it again at
/// once: the loop of an app that computes without pause, or a debugger running it, would then keep the device forever while the
/// pages and the file watcher wait.
pub struct FairMutex<T> {
    value: Mutex<T>,
    /// The next ticket to give, and the ticket whose turn it is.
    turns: Mutex<(u64, u64)>,
    next: Condvar,
}

pub struct FairGuard<'a, T> {
    lock: &'a FairMutex<T>,
    guard: Option<MutexGuard<'a, T>>,
}

impl<T> FairMutex<T> {
    pub fn new(value: T) -> Self {
        Self {
            value: Mutex::new(value),
            turns: Mutex::new((0, 0)),
            next: Condvar::new(),
        }
    }

    pub fn lock(&self) -> FairGuard<'_, T> {
        let recover = std::sync::PoisonError::into_inner;
        let mut turns = self.turns.lock().unwrap_or_else(recover);
        let ticket = turns.0;
        turns.0 += 1;
        while turns.1 != ticket {
            turns = self.next.wait(turns).unwrap_or_else(recover);
        }
        drop(turns);
        let guard = self
            .value
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        FairGuard {
            lock: self,
            guard: Some(guard),
        }
    }
}

impl<T> Drop for FairGuard<'_, T> {
    fn drop(&mut self) {
        self.guard = None;
        let mut turns = self
            .lock
            .turns
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        turns.1 += 1;
        self.lock.next.notify_all();
    }
}

impl<T> std::ops::Deref for FairGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.guard.as_deref().expect("held until dropped")
    }
}

impl<T> std::ops::DerefMut for FairGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.guard.as_deref_mut().expect("held until dropped")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thread that takes the lock again as soon as it releases it does not keep the others waiting.
    #[test]
    fn the_lock_is_taken_in_turn() {
        let lock = Arc::new(FairMutex::new(0u64));
        let stop = Arc::new(AtomicBool::new(false));
        let greedy = {
            let (lock, stop) = (Arc::clone(&lock), Arc::clone(&stop));
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let mut value = lock.lock();
                    *value += 1;
                    std::thread::sleep(Duration::from_millis(2));
                }
            })
        };
        std::thread::sleep(Duration::from_millis(20));
        let asked = Instant::now();
        for _ in 0..20 {
            drop(lock.lock());
        }
        stop.store(true, Ordering::Relaxed);
        greedy.join().unwrap();
        // Each turn waits at most for the greedy thread's current hold (2 ms): 20 turns well under a second.
        assert!(
            asked.elapsed() < Duration::from_millis(500),
            "{:?}",
            asked.elapsed()
        );
    }
}
