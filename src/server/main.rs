//! `nwasabi` — web server to try the emulator (cargo feature `serve`).
//!
//! It serves the demo page and the WebAssembly version of nwasabi: the emulation itself
//! runs in the browser, not in this binary. With `--nwa`, the page is served already loaded
//! with the application: it fetches it from `/__nwasabi/preload`. With `--nmk`, the key mapping
//! (checked at startup) is at `/__nwasabi/nmk`.
//!
//! The site (built by `build.rs`) is embedded in the binary by `rust-embed`. The only disk reads
//! are those of the files given at startup (`--nwa`, `--data`, `--nmk`, `--nfs`, `--flash`, `--nds`): re-read on
//! every request, so that the page can reload them when they change
//! (`/__nwasabi/version` gives their stamp). No path from the request is ever read.

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::State;
use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use clap::{Parser, ValueEnum};
use rust_embed::RustEmbed;
use serde_json::{Value, json};

mod player;
mod remote;

/// The site, built by `build.rs` (folder given by `NWASABI_WEB_DIST`).
#[derive(RustEmbed)]
#[folder = "$NWASABI_WEB_DIST"]
struct Site;

/// Calculator model.
#[derive(Clone, Copy, ValueEnum)]
enum ModelOpt {
    N0110,
    N0115,
    N0120,
}

/// Layout of the emulated firmware.
#[derive(Clone, Copy, ValueEnum)]
enum FirmwareOpt {
    /// Surveyed devices (Epsilon 23–24), the one that eadkp applications assume
    #[value(name = "24")]
    V24,
    /// Official Epsilon 26.4.0
    #[value(name = "26.4.0")]
    V26,
}

/// nwasabi: demo web server of the NumWorks application (.nwa) emulator.
#[derive(Parser)]
#[command(name = "nwasabi", version)]
struct Options {
    /// Application to preload in the page
    #[arg(long, value_name = "FILE.nwa")]
    nwa: Option<PathBuf>,
    /// Key mapping to load in the page (.nmk file)
    #[arg(long, value_name = "FILE.nmk")]
    nmk: Option<PathBuf>,
    /// Calculator files to load in the page (.nfs file)
    #[arg(long, value_name = "FILE.nfs")]
    nfs: Option<PathBuf>,
    /// Folder of the application's sources: the debugging page reads there the text of the files that the DWARF information names
    #[arg(long, value_name = "FOLDER")]
    src: Option<PathBuf>,
    /// Bytes to place in flash next to the application (.nfd file: see `nwasabi-cli flash pack`)
    #[arg(long, value_name = "FILE.nfd")]
    flash: Option<PathBuf>,
    /// State to resume in the page (.nds file)
    #[arg(long, value_name = "FILE.nds")]
    nds: Option<PathBuf>,
    /// Calculator model
    #[arg(long, value_enum, ignore_case = true, default_value = "n0110")]
    model: ModelOpt,
    /// Firmware layout
    #[arg(long, value_enum, default_value = "24")]
    firmware: FirmwareOpt,
    /// External data of the application
    #[arg(long, value_name = "FILE", requires = "nwa")]
    data: Option<PathBuf>,
    /// Port to listen on (0: any free port)
    #[arg(long, default_value_t = 8080)]
    port: u16,
    /// Address to listen on (default: this machine only)
    #[arg(long, default_value = "127.0.0.1")]
    host: String,
    /// Opens the page in the browser
    #[arg(long)]
    open: bool,
    /// Port of a GDB server: a debugger (GDB, LLDB, VS Code...) connects to it to debug the page's emulation, the same one
    /// that you see and control. You must also enable "Accept a GDB debugger" in the page's Debugging tab (disabled
    /// by default). Without this option, nothing listens
    #[arg(long, value_name = "PORT")]
    gdb: Option<u16>,
    /// Like `--gdb`, but without a page: the debugger drives a separate emulation of the `--nwa` application, which restarts from zero at
    /// each connection with the file as it is on disk
    #[arg(long, value_name = "PORT", requires = "nwa", conflicts_with = "gdb")]
    gdb_headless: Option<u16>,
    /// Accept a debugger from the start, without enabling it in the page (only when listening on this machine: a debugger
    /// can write anywhere in memory)
    #[arg(long, requires = "gdb")]
    gdb_accept: bool,
    /// Reload the app as soon as its file (`--nwa`, `--data`, `--flash`) changes on disk, whatever the page's setting. With
    /// `--gdb`, the server reloads it itself, even when no page is open
    #[arg(long)]
    auto_reload: bool,
    /// Write the ELF of the running app to this file, each time it changes (app reloaded, model changed): GDB and editors
    /// read its symbols. Needs `--gdb` or `--gdb-headless`
    #[arg(long, value_name = "FILE.elf")]
    elf_out: Option<PathBuf>,
}

/// A new session, with the `--nwa` application as it is on disk now.
fn gdb_session(served: &Served) -> Result<nwasabi::session::Session, String> {
    let nwa = served.nwa.as_ref().ok_or("--gdb-headless needs --nwa")?;
    let bytes = std::fs::read(nwa).map_err(|e| format!("{}: {e}", nwa.display()))?;
    let mut request = json!({
        "cmd": "load",
        "model": served.model,
        "firmware": served.firmware,
        "nwa": nwasabi::json::base64_encode(&bytes),
    });
    if let Some(path) = &served.data {
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        request["data"] = json!(nwasabi::json::base64_encode(&data));
    }
    if let Some(path) = &served.flash {
        request["nfd"] = parse_json(path, &read_text(path)?)?;
    }
    let mut session = nwasabi::session::Session::new();
    let reply = session.handle_line(&request.to_string());
    if reply.contains("\"ok\":true") {
        if let Some(path) = &served.elf_out {
            let elf = session.handle(&json!({ "cmd": "export_elf" }));
            if let Some(bytes) = elf["elf"].as_str().and_then(nwasabi::json::base64_decode) {
                remote::write_atomic(path, &bytes)
                    .map_err(|e| format!("--elf-out: {}: {e}", path.display()))?;
            }
        }
        Ok(session)
    } else {
        Err(format!("{}: {reply}", nwa.display()))
    }
}

/// The GDB server without a page: one debugger at a time, each on a new emulation of the application.
fn serve_gdb(served: Arc<Served>, listener: std::net::TcpListener) {
    for stream in listener.incoming().flatten() {
        match gdb_session(&served) {
            Ok(mut session) => {
                if let Err(e) = nwasabi::gdb::serve_connection(&mut session, stream) {
                    eprintln!("GDB: connection interrupted: {e}");
                }
            }
            Err(message) => eprintln!("GDB: {message}"),
        }
    }
}

/// The files given at startup, re-read on every request.
struct Served {
    nwa: Option<PathBuf>,
    data: Option<PathBuf>,
    nmk: Option<PathBuf>,
    nfs: Option<PathBuf>,
    flash: Option<PathBuf>,
    src: Option<PathBuf>,
    nds: Option<PathBuf>,
    model: &'static str,
    firmware: &'static str,
    /// With `--gdb`: the device run by the server, which the pages show, and the port debuggers connect to.
    remote: Option<(Arc<remote::Remote>, u16)>,
    /// `--auto-reload`.
    auto_reload: bool,
    /// `--elf-out`.
    elf_out: Option<PathBuf>,
}

type Shared = Arc<Served>;

fn read_text(path: &std::path::Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// A JSON document read from disk, its `{"url": ...}` links followed (paths relative to its folder): the page receives
/// the bytes, it could not read a path from the server's disk.
fn parse_json(path: &std::path::Path, text: &str) -> Result<nwasabi::json::Value, String> {
    let mut document =
        nwasabi::json::parse(text).map_err(|e| format!("{}: invalid JSON: {e}", path.display()))?;
    let base = path.parent().unwrap_or(std::path::Path::new("."));
    nwasabi::formats::links::resolve_from(&mut document, base)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(document)
}

/// The text to give to the page: the file as is, or the rewritten document if links were followed in it.
fn served_text(text: String, document: &nwasabi::json::Value) -> String {
    let original = nwasabi::json::parse(&text).ok();
    if original
        .as_ref()
        .is_some_and(nwasabi::formats::links::has_links)
    {
        document.to_string()
    } else {
        text
    }
}

/// The `--nmk` file, checked.
fn load_nmk(path: &std::path::Path) -> Result<String, String> {
    let text = read_text(path)?;
    nwasabi::keymap::KeyMap::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(text)
}

/// The `--nfs` file, checked.
fn load_nfs(path: &std::path::Path) -> Result<String, String> {
    let text = read_text(path)?;
    let document = parse_json(path, &text)?;
    nwasabi::formats::nfs::parse(&document).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(served_text(text, &document))
}

/// The `--flash` file, checked.
fn load_nfd(path: &std::path::Path) -> Result<String, String> {
    let text = read_text(path)?;
    let document = parse_json(path, &text)?;
    nwasabi::formats::nfd::parse(&document).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(served_text(text, &document))
}

/// The `--nds` file, checked.
fn load_nds(path: &std::path::Path) -> Result<String, String> {
    let text = read_text(path)?;
    let document = parse_json(path, &text)?;
    nwasabi::formats::nds::restore(&document, None)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(served_text(text, &document))
}

/// The `--nwa` application (and its `--data`), as they are on disk now.
fn load_preload(served: &Served) -> Result<Option<Value>, String> {
    use nwasabi::json::base64_encode;
    let Some(path) = &served.nwa else {
        return Ok(None);
    };
    let nwa = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let data = match &served.data {
        Some(p) => Some(std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?),
        None => None,
    };
    let name = path.file_name().map_or(path.display().to_string(), |n| {
        n.to_string_lossy().into_owned()
    });
    Ok(Some(json!({
        "name": name,
        "model": served.model,
        "firmware": served.firmware,
        "nwa": base64_encode(&nwa),
        "data": data.as_deref().map(base64_encode),
    })))
}

/// The stamp of the app's files on disk (`--nwa`, `--data`, `--flash`): it changes when one of them changes.
fn app_stamp(served: &Served) -> String {
    [&served.nwa, &served.data, &served.flash]
        .map(stamp)
        .map(|v| v.to_string())
        .join("/")
}

/// With `--gdb`, the server loads what it was given itself (app, flash data, state, files), in the page's order: any page
/// that opens shows it, without loading it again.
fn load_remote(served: &Served, player: &mut player::Player) -> Result<(), String> {
    if let Some(preload) = load_preload(served)? {
        player.change_model(served.model, Some(served.firmware));
        let nwa = preload["nwa"]
            .as_str()
            .and_then(nwasabi::json::base64_decode)
            .unwrap_or_default();
        let data = preload["data"]
            .as_str()
            .and_then(nwasabi::json::base64_decode);
        let flash = match &served.flash {
            Some(path) => Some(parse_json(path, &read_text(path)?)?),
            None => None,
        };
        let name = preload["name"].as_str().unwrap_or_default().to_owned();
        if !player.load(nwa, &name, data, flash) && !player.state_needs_data() {
            return Err(format!("{name}: {}", player.state_error()));
        }
    }
    if let Some(path) = &served.nds {
        let document = parse_json(path, &read_text(path)?)?;
        if !player.restore(document) {
            return Err(format!("{}: {}", path.display(), player.state_error()));
        }
    }
    if let Some(path) = &served.nfs {
        let reply = player.request(json!({ "cmd": "fs_import", "nfs": parse_json(path, &read_text(path)?)?, "replace": true }), false);
        if reply["ok"] != true {
            return Err(format!("{}: {}", path.display(), reply["error"]));
        }
    }
    Ok(())
}

/// `--auto-reload` with `--gdb`: the server watches the app's files and reloads the device as soon as one changes.
fn watch_app(served: Arc<Served>, remote: Arc<remote::Remote>) {
    let mut seen = app_stamp(&served);
    loop {
        std::thread::sleep(std::time::Duration::from_millis(250));
        let now = app_stamp(&served);
        if now == seen {
            continue;
        }
        seen = now.clone();
        let Ok(Some(preload)) = load_preload(&served) else {
            continue;
        };
        let flash = match &served.flash {
            Some(path) => match read_text(path).and_then(|text| parse_json(path, &text)) {
                Ok(document) => Some(document),
                Err(message) => {
                    eprintln!("{message}");
                    continue;
                }
            },
            None => None,
        };
        let mut player = remote.lock();
        let nwa = preload["nwa"]
            .as_str()
            .and_then(nwasabi::json::base64_decode)
            .unwrap_or_default();
        let data = preload["data"]
            .as_str()
            .and_then(nwasabi::json::base64_decode);
        let name = preload["name"].as_str().unwrap_or_default().to_owned();
        player.load(nwa, &name, data, flash);
        remote.write_elf(&mut player);
        remote.set_synced(now);
    }
}

/// A read or check error, as JSON (code 422) so that the page can display it.
fn failure(message: String) -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({ "error": message })),
    )
        .into_response()
}

async fn health() -> Json<Value> {
    Json(json!({ "ok": true }))
}

/// What the page knows of the GDB server: whether there is one, its port, whether a debugger is accepted and how many are connected.
async fn gdb_status(State(served): State<Shared>) -> Json<Value> {
    match &served.remote {
        Some((remote, port)) => Json(
            json!({ "enabled": true, "port": port, "attached": remote.accepted(), "forced": remote.forced(), "clients": remote.clients() }),
        ),
        None => Json(json!({ "enabled": false })),
    }
}

/// The page accepts a debugger or not: `{ "on": true | false }`.
async fn gdb_accept(State(served): State<Shared>, Json(body): Json<Value>) -> StatusCode {
    let Some((remote, _)) = &served.remote else {
        return StatusCode::NOT_FOUND;
    };
    remote.set_accepted(body["on"].as_bool().unwrap_or(false));
    StatusCode::NO_CONTENT
}

/// Where the emulation runs: `{ "server": true }` when the server runs it (the page then connects to `/__nwasabi/remote`).
async fn emulation(State(served): State<Shared>) -> Json<Value> {
    Json(json!({ "server": served.remote.is_some(), "autoReload": served.auto_reload }))
}

/// `GET /__nwasabi/elf/wait?timeout=<ms>`: answers once the device runs the app's files as they are on disk now, and their
/// ELF is written (`--elf-out`). A build task calls it before starting the debugger, so that GDB never reads the old ELF.
/// 200 when in step, 504 after the timeout (10 s by default), 409 without `--gdb` and `--auto-reload`.
async fn elf_wait(State(served): State<Shared>, uri: Uri) -> Response {
    let Some((remote, _)) = served.remote.clone().filter(|_| served.auto_reload) else {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "error": "needs --gdb and --auto-reload" })),
        )
            .into_response();
    };
    let timeout = query_value(&uri, "timeout")
        .and_then(|t| t.parse().ok())
        .unwrap_or(10_000);
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout);
    loop {
        if remote
            .synced()
            .is_some_and(|synced| synced == app_stamp(&served))
        {
            return Json(json!({ "ok": true })).into_response();
        }
        if std::time::Instant::now() >= deadline {
            return (
                StatusCode::GATEWAY_TIMEOUT,
                Json(json!({ "error": "the app on disk is not loaded yet" })),
            )
                .into_response();
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// A page connects to the device run by the server.
async fn remote_socket(
    State(served): State<Shared>,
    ws: axum::extract::ws::WebSocketUpgrade,
) -> Response {
    match &served.remote {
        Some((remote, _)) => remote::upgrade(Arc::clone(remote), ws),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn preload(State(served): State<Shared>) -> Response {
    match load_preload(&served) {
        Ok(found) => Json(found.unwrap_or(Value::Null)).into_response(),
        Err(message) => failure(message),
    }
}

/// The stamp of a given file (size and modification date): it changes when the file changes.
fn stamp(path: &Option<PathBuf>) -> Value {
    let Some(path) = path else {
        return Value::Null;
    };
    let text = std::fs::metadata(path).map_or_else(
        |_| "absent".to_owned(),
        |meta| {
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            format!("{}-{modified}", meta.len())
        },
    );
    Value::String(text)
}

/// The stamps of all the given files: the page compares them to know what changed.
async fn version(State(served): State<Shared>) -> Json<Value> {
    Json(json!({
        "nwa": stamp(&served.nwa),
        "data": stamp(&served.data),
        "nmk": stamp(&served.nmk),
        "nfs": stamp(&served.nfs),
        "flash": stamp(&served.flash),
        "nds": stamp(&served.nds),
    }))
}

/// A file given at startup (`--nmk`, `--nfs`, `--nds`), as is (404 without it).
fn given(path: &Option<PathBuf>, load: fn(&std::path::Path) -> Result<String, String>) -> Response {
    match path {
        Some(path) => match load(path) {
            Ok(text) => ([(header::CONTENT_TYPE, "application/json")], text).into_response(),
            Err(message) => failure(message),
        },
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn nmk(State(served): State<Shared>) -> Response {
    given(&served.nmk, load_nmk)
}

async fn nfs(State(served): State<Shared>) -> Response {
    given(&served.nfs, load_nfs)
}

/// The (decoded) value of the `key` parameter of the request.
fn query_value(uri: &Uri, key: &str) -> Option<String> {
    let query = uri.query()?;
    let (_, value) = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == key)?;
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if bytes
                .get(i + 1..i + 3)
                .is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit)) =>
            {
                out.push(
                    u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?, 16).ok()?,
                );
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// The files (relative path, full path) of the sources folder, searching at most eight levels deep.
fn source_files(root: &std::path::Path) -> Vec<(String, PathBuf)> {
    fn walk(
        dir: &std::path::Path,
        root: &std::path::Path,
        depth: u32,
        out: &mut Vec<(String, PathBuf)>,
    ) {
        if depth > 8 || out.len() > 20_000 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "node_modules" || name == "target" {
                continue;
            }
            match entry.file_type() {
                Ok(t) if t.is_dir() => walk(&path, root, depth + 1, out),
                Ok(t) if t.is_file() => {
                    let relative = path
                        .strip_prefix(root)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('\\', "/");
                    out.push((relative, path));
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, 0, &mut out);
    out
}

/// The text of the source file that `name` designates (a path from the debug information). The request is never used as
/// a path: it serves to choose among the files of the folder given at startup, by the end of their path.
async fn source(State(served): State<Shared>, uri: Uri) -> Response {
    let (Some(root), Some(name)) = (&served.src, query_value(&uri, "name")) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let wanted = name.replace('\\', "/");
    let wanted = wanted.trim_start_matches("./").trim_start_matches('/');
    let files = source_files(root);
    // The file whose path ends like the requested path (the longest match wins), otherwise the same file name.
    let by_suffix = files
        .iter()
        .filter(|(relative, _)| {
            wanted == relative
                || wanted.ends_with(&format!("/{relative}"))
                || relative.ends_with(&format!("/{wanted}"))
        })
        .max_by_key(|(relative, _)| relative.len());
    let base = wanted.rsplit('/').next().unwrap_or(wanted);
    let found = by_suffix.or_else(|| {
        files
            .iter()
            .find(|(relative, _)| relative.rsplit('/').next() == Some(base))
    });
    let Some((_, path)) = found else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match std::fs::read(path) {
        Ok(bytes) if bytes.len() <= 2 << 20 => (
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            String::from_utf8_lossy(&bytes).into_owned(),
        )
            .into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn flash(State(served): State<Shared>) -> Response {
    given(&served.flash, load_nfd)
}

async fn nds(State(served): State<Shared>) -> Response {
    given(&served.nds, load_nds)
}

/// A file of the site; the MIME type (including `application/wasm`, needed to compile a
/// module while streaming) is deduced from the extension by `rust-embed`.
async fn site(uri: Uri) -> Response {
    let path = match uri.path().trim_start_matches('/') {
        "" => "index.html",
        other => other,
    };
    match Site::get(path) {
        Some(file) => (
            [
                (header::CONTENT_TYPE, file.metadata.mimetype().to_owned()),
                (header::CACHE_CONTROL, "no-cache".to_owned()),
            ],
            file.data,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, format!("not found: {}", uri.path())).into_response(),
    }
}

fn open_browser(url: &str) {
    let (program, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(target_os = "windows") {
        ("cmd", vec!["/C", "start", "", url])
    } else {
        ("xdg-open", vec![url])
    };
    if std::process::Command::new(program)
        .args(args)
        .spawn()
        .is_err()
    {
        eprintln!("cannot open the browser: open {url} by hand");
    }
}

async fn run(options: Options) -> Result<(), String> {
    if options.gdb_accept && !["127.0.0.1", "::1", "localhost"].contains(&options.host.as_str()) {
        return Err(format!(
            "--gdb-accept only works when listening on this machine (--host 127.0.0.1, ::1 or localhost), not {}: a debugger can write anywhere in memory",
            options.host
        ));
    }
    if options.elf_out.is_some() && options.gdb.is_none() && options.gdb_headless.is_none() {
        return Err("--elf-out needs --gdb or --gdb-headless".to_owned());
    }
    let model = match options.model {
        ModelOpt::N0110 => "n0110",
        ModelOpt::N0115 => "n0115",
        ModelOpt::N0120 => "n0120",
    };
    let firmware = match options.firmware {
        FirmwareOpt::V24 => "24",
        FirmwareOpt::V26 => "26.4.0",
    };
    let served = Served {
        nwa: options.nwa.clone(),
        data: options.data.clone(),
        nmk: options.nmk.clone(),
        nfs: options.nfs.clone(),
        flash: options.flash.clone(),
        src: options.src.clone(),
        nds: options.nds.clone(),
        model,
        firmware,
        remote: None,
        auto_reload: options.auto_reload,
        elf_out: options.elf_out.clone(),
    };
    // Everything is checked once first: an invalid file stops the server before it listens.
    load_preload(&served)?;
    if let Some(path) = &served.nmk {
        load_nmk(path)?;
    }
    if let Some(path) = &served.nfs {
        load_nfs(path)?;
    }
    if let Some(path) = &served.flash {
        load_nfd(path)?;
    }
    if let Some(path) = &served.nds {
        load_nds(path)?;
    }

    let mut served = served;
    // `--gdb`: the server runs the emulation itself; the pages show it and debuggers connect to it directly.
    let mut gdb_listener = None;
    if let Some(gdb_port) = options.gdb {
        let listener = std::net::TcpListener::bind((options.host.as_str(), gdb_port))
            .map_err(|e| format!("GDB {}:{gdb_port}: {e}", options.host))?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        if options.gdb_accept {
            println!("GDB: {address} (target remote {address}); debugger accepted (--gdb-accept)");
        } else {
            println!(
                "GDB: {address} (target remote {address}); to enable in the page's Debugging tab"
            );
        }
        let remote = remote::Remote::new(served.elf_out.clone());
        if options.gdb_accept {
            remote.force_accept();
        }
        {
            let mut player = remote.lock();
            load_remote(&served, &mut player)?;
            remote.write_elf(&mut player);
        }
        remote.set_synced(app_stamp(&served));
        remote.spawn_loop();
        served.remote = Some((remote, address.port()));
        gdb_listener = Some(listener);
    }
    let served = Arc::new(served);
    if let (Some(listener), Some((remote, _))) = (gdb_listener, served.remote.clone()) {
        if served.auto_reload && served.nwa.is_some() {
            let (served, remote) = (Arc::clone(&served), Arc::clone(&remote));
            std::thread::spawn(move || watch_app(served, remote));
        }
        std::thread::spawn(move || remote::serve_gdb(remote, listener));
    }
    // `--gdb-headless`: a separate emulation, without a page.
    if let Some(gdb_port) = options.gdb_headless {
        gdb_session(&served)?; // the file must be valid before listening
        let listener = std::net::TcpListener::bind((options.host.as_str(), gdb_port))
            .map_err(|e| format!("GDB {}:{gdb_port}: {e}", options.host))?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        println!("GDB: {address} (target remote {address})");
        let shared = Arc::clone(&served);
        std::thread::spawn(move || serve_gdb(shared, listener));
    }

    let app = Router::new()
        .route("/__nwasabi/health", get(health))
        .route("/__nwasabi/gdb", get(gdb_status))
        .route("/__nwasabi/gdb/accept", post(gdb_accept))
        .route("/__nwasabi/emulation", get(emulation))
        .route("/__nwasabi/elf/wait", get(elf_wait))
        .route("/__nwasabi/remote", get(remote_socket))
        .route("/__nwasabi/preload", get(preload))
        .route("/__nwasabi/version", get(version))
        .route("/__nwasabi/nmk", get(nmk))
        .route("/__nwasabi/nfs", get(nfs))
        .route("/__nwasabi/flash", get(flash))
        .route("/__nwasabi/source", get(source))
        .route("/__nwasabi/nds", get(nds))
        .fallback(get(site))
        .with_state(served)
        // The WebAssembly module (1.2 MiB) and the JavaScript are sent compressed to the browsers that accept it.
        .layer(tower_http::compression::CompressionLayer::new());

    let (host, port) = (options.host.as_str(), options.port);
    let listener = tokio::net::TcpListener::bind((host, port))
        .await
        .map_err(|e| format!("{host}:{port}: {e}"))?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    let url = format!("http://{address}/");
    println!("{url}");
    if options.open {
        open_browser(&url);
    }
    axum::serve(listener, app).await.map_err(|e| e.to_string())
}

#[tokio::main]
async fn main() {
    if let Err(message) = run(Options::parse()).await {
        eprintln!("error: {message}");
        std::process::exit(1);
    }
}
