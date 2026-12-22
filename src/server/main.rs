//! `nwasabi` — serveur web pour essayer l'émulateur (feature cargo `serve`).
//!
//! Il sert la page de démonstration et la version WebAssembly de nwasabi : l'émulation elle-même
//! s'exécute dans le navigateur, pas dans ce binaire. Avec `--nwa`, la page est servie déjà chargée
//! avec l'application : elle la récupère sur `/__nwasabi/preload`. Avec `--nmk`, le mapping des touches
//! (vérifié au démarrage) est sur `/__nwasabi/nmk`.
//!
//! Le site (construit par `build.rs`) est embarqué dans le binaire par `rust-embed`. Le seul disque lu
//! est celui des fichiers donnés au démarrage (`--nwa`, `--data`, `--nmk`, `--nfs`, `--flash`, `--nds`) : relus à
//! chaque requête, pour que la page puisse les recharger quand ils changent
//! (`/__nwasabi/version` donne leur empreinte). Aucun chemin de la requête n'est jamais lu.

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

/// Le site, construit par `build.rs` (dossier donné par `NWASABI_WEB_DIST`).
#[derive(RustEmbed)]
#[folder = "$NWASABI_WEB_DIST"]
struct Site;

/// Modèle de calculatrice.
#[derive(Clone, Copy, ValueEnum)]
enum ModelOpt {
    N0110,
    N0115,
    N0120,
}

/// Disposition du firmware émulé.
#[derive(Clone, Copy, ValueEnum)]
enum FirmwareOpt {
    /// Appareils relevés (Epsilon 23–24), celle que supposent les applications eadkp
    #[value(name = "24")]
    V24,
    /// Epsilon 26.4.0 officiel
    #[value(name = "26.4.0")]
    V26,
}

/// nwasabi : serveur web de démonstration de l'émulateur d'applications NumWorks (.nwa).
#[derive(Parser)]
#[command(name = "nwasabi", version)]
struct Options {
    /// Application à précharger dans la page
    #[arg(long, value_name = "FICHIER.nwa")]
    nwa: Option<PathBuf>,
    /// Mapping des touches à charger dans la page (fichier .nmk)
    #[arg(long, value_name = "FICHIER.nmk")]
    nmk: Option<PathBuf>,
    /// Fichiers de la calculatrice à charger dans la page (fichier .nfs)
    #[arg(long, value_name = "FICHIER.nfs")]
    nfs: Option<PathBuf>,
    /// Dossier des sources de l'application : la page de débogage y lit le texte des fichiers que désignent les informations DWARF
    #[arg(long, value_name = "DOSSIER")]
    src: Option<PathBuf>,
    /// Octets à placer en flash à côté de l'application (fichier .nfd : voir `nwasabi-cli flash pack`)
    #[arg(long, value_name = "FICHIER.nfd")]
    flash: Option<PathBuf>,
    /// État à reprendre dans la page (fichier .nds)
    #[arg(long, value_name = "FICHIER.nds")]
    nds: Option<PathBuf>,
    /// Modèle de calculatrice
    #[arg(long, value_enum, ignore_case = true, default_value = "n0110")]
    model: ModelOpt,
    /// Disposition du firmware
    #[arg(long, value_enum, default_value = "24")]
    firmware: FirmwareOpt,
    /// Données externes de l'application
    #[arg(long, value_name = "FICHIER", requires = "nwa")]
    data: Option<PathBuf>,
    /// Port d'écoute (0 : un port libre)
    #[arg(long, default_value_t = 8080)]
    port: u16,
    /// Adresse d'écoute (par défaut : cette machine seulement)
    #[arg(long, default_value = "127.0.0.1")]
    host: String,
    /// Ouvre la page dans le navigateur
    #[arg(long)]
    open: bool,
    /// Port d'un serveur GDB : un débogueur (GDB, LLDB, VS Code…) s'y branche pour déboguer l'émulation de la page, la même que
    /// celle qu'on voit et qu'on commande. Il faut aussi activer « Débogueur GDB » dans l'onglet Débogage de la page (désactivé
    /// par défaut). Sans cette option, rien n'écoute
    #[arg(long, value_name = "PORT")]
    gdb: Option<u16>,
    /// Comme `--gdb`, mais sans page : le débogueur pilote une émulation à part de l'application `--nwa`, qui repart de zéro à
    /// chaque connexion avec le fichier tel qu'il est sur le disque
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

/// Une session neuve, avec l'application `--nwa` telle qu'elle est sur le disque maintenant.
fn gdb_session(served: &Served) -> Result<nwasabi::session::Session, String> {
    let nwa = served.nwa.as_ref().ok_or("--gdb-headless demande --nwa")?;
    let bytes = std::fs::read(nwa).map_err(|e| format!("{} : {e}", nwa.display()))?;
    let mut request = json!({
        "cmd": "load",
        "model": served.model,
        "firmware": served.firmware,
        "nwa": nwasabi::json::base64_encode(&bytes),
    });
    if let Some(path) = &served.data {
        let data = std::fs::read(path).map_err(|e| format!("{} : {e}", path.display()))?;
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
        Err(format!("{} : {reply}", nwa.display()))
    }
}

/// Le serveur GDB sans page : un débogueur à la fois, chacun sur une émulation neuve de l'application.
fn serve_gdb(served: Arc<Served>, listener: std::net::TcpListener) {
    for stream in listener.incoming().flatten() {
        match gdb_session(&served) {
            Ok(mut session) => {
                if let Err(e) = nwasabi::gdb::serve_connection(&mut session, stream) {
                    eprintln!("GDB : connexion interrompue : {e}");
                }
            }
            Err(message) => eprintln!("GDB : {message}"),
        }
    }
}

/// Les fichiers donnés au démarrage, relus à chaque requête.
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
    std::fs::read_to_string(path).map_err(|e| format!("{} : {e}", path.display()))
}

/// Un document JSON lu sur le disque, ses liens `{"url": …}` suivis (chemins relatifs à son dossier) : la page reçoit
/// les octets, elle ne pourrait pas lire un chemin du disque du serveur.
fn parse_json(path: &std::path::Path, text: &str) -> Result<nwasabi::json::Value, String> {
    let mut document = nwasabi::json::parse(text)
        .map_err(|e| format!("{} : JSON invalide : {e}", path.display()))?;
    let base = path.parent().unwrap_or(std::path::Path::new("."));
    nwasabi::formats::links::resolve_from(&mut document, base)
        .map_err(|e| format!("{} : {e}", path.display()))?;
    Ok(document)
}

/// Le texte à donner à la page : le fichier tel quel, ou le document réécrit si des liens y ont été suivis.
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

/// Le fichier `--nmk`, vérifié.
fn load_nmk(path: &std::path::Path) -> Result<String, String> {
    let text = read_text(path)?;
    nwasabi::keymap::KeyMap::parse(&text).map_err(|e| format!("{} : {e}", path.display()))?;
    Ok(text)
}

/// Le fichier `--nfs`, vérifié.
fn load_nfs(path: &std::path::Path) -> Result<String, String> {
    let text = read_text(path)?;
    let document = parse_json(path, &text)?;
    nwasabi::formats::nfs::parse(&document).map_err(|e| format!("{} : {e}", path.display()))?;
    Ok(served_text(text, &document))
}

/// Le fichier `--flash`, vérifié.
fn load_nfd(path: &std::path::Path) -> Result<String, String> {
    let text = read_text(path)?;
    let document = parse_json(path, &text)?;
    nwasabi::formats::nfd::parse(&document).map_err(|e| format!("{} : {e}", path.display()))?;
    Ok(served_text(text, &document))
}

/// Le fichier `--nds`, vérifié.
fn load_nds(path: &std::path::Path) -> Result<String, String> {
    let text = read_text(path)?;
    let document = parse_json(path, &text)?;
    nwasabi::formats::nds::restore(&document, None)
        .map_err(|e| format!("{} : {e}", path.display()))?;
    Ok(served_text(text, &document))
}

/// L'application `--nwa` (et ses données `--data`), telles qu'elles sont sur le disque maintenant.
fn load_preload(served: &Served) -> Result<Option<Value>, String> {
    use nwasabi::json::base64_encode;
    let Some(path) = &served.nwa else {
        return Ok(None);
    };
    let nwa = std::fs::read(path).map_err(|e| format!("{} : {e}", path.display()))?;
    let data = match &served.data {
        Some(p) => Some(std::fs::read(p).map_err(|e| format!("{} : {e}", p.display()))?),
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

/// Une erreur de lecture ou de vérification, en JSON (code 422) pour que la page puisse l'afficher.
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

/// L'empreinte d'un fichier donné (taille et date de modification) : elle change quand il change.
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

/// Les empreintes de tous les fichiers donnés : la page les compare pour savoir ce qui a changé.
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

/// Un fichier donné au démarrage (`--nmk`, `--nfs`, `--nds`), tel quel (404 sans lui).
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

/// La valeur (décodée) du paramètre `key` de la requête.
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

/// Les fichiers (chemin relatif, chemin complet) du dossier des sources, en cherchant sur huit niveaux au plus.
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

/// Le texte du fichier source que désigne `name` (un chemin des informations de débogage). La requête n'est jamais utilisée comme
/// chemin : elle sert à choisir parmi les fichiers du dossier donné au démarrage, par la fin de leur chemin.
async fn source(State(served): State<Shared>, uri: Uri) -> Response {
    let (Some(root), Some(name)) = (&served.src, query_value(&uri, "name")) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let wanted = name.replace('\\', "/");
    let wanted = wanted.trim_start_matches("./").trim_start_matches('/');
    let files = source_files(root);
    // Le fichier dont le chemin se termine comme le chemin demandé (le plus long accord gagne), sinon le même nom de fichier.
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

/// Un fichier du site ; le type MIME (dont `application/wasm`, indispensable pour compiler un
/// module en continu) est déduit de l'extension par `rust-embed`.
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
        None => (
            StatusCode::NOT_FOUND,
            format!("introuvable : {}", uri.path()),
        )
            .into_response(),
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
        eprintln!("impossible d'ouvrir le navigateur : ouvrir {url} à la main");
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
    // Tout est vérifié une première fois : un fichier invalide arrête le serveur avant qu'il écoute.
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
            .map_err(|e| format!("GDB {}:{gdb_port} : {e}", options.host))?;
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
    // `--gdb-headless` : une émulation à part, sans page.
    if let Some(gdb_port) = options.gdb_headless {
        gdb_session(&served)?; // le fichier doit être valide avant d'écouter
        let listener = std::net::TcpListener::bind((options.host.as_str(), gdb_port))
            .map_err(|e| format!("GDB {}:{gdb_port} : {e}", options.host))?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        println!("GDB : {address} (target remote {address})");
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
        // Le module WebAssembly (1,2 Mio) et le JavaScript arrivent compressés aux navigateurs qui l'acceptent.
        .layer(tower_http::compression::CompressionLayer::new());

    let (host, port) = (options.host.as_str(), options.port);
    let listener = tokio::net::TcpListener::bind((host, port))
        .await
        .map_err(|e| format!("{host}:{port} : {e}"))?;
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
        eprintln!("erreur : {message}");
        std::process::exit(1);
    }
}
