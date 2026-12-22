//! Builds the website that the `nwasabi` server embeds (`serve` feature only).
//!
//! Three steps, all in the build folder (`OUT_DIR`), never in the source tree:
//! 1. make sure the `wasm32-unknown-unknown` target is installed (`rustup target add`);
//! 2. compile the nwasabi WebAssembly module with a nested `cargo` (separate target folder,
//!    otherwise cargo's lock would block it);
//! 3. build with Node (`npm ci`, then `@nwasabi/js` in TypeScript, then the Vue interface in `web/`)
//!    on a copy of the site's npm workspaces (slimmed-down `package.json`, `packages/js`, `web`) placed in `OUT_DIR`.
//!
//! The paths are decided here and then given to the tools: to Vite through `NWASABI_WASM` and
//! `NWASABI_WEB_OUT`, to the rest of the build through `NWASABI_WEB_DIST` (read by `rust-embed`).
//!
//! `NWASABI_NO_WEB=1` skips all of this: the server then contains only a page that explains
//! how to build the interface (useful to compile without Node).
//!
//! `NWASABI_WEB_DIR=folder` also skips all of this, but embeds a site that is **already built** (for example
//! `web/dist` after `just build-emulator`): this is how the release binaries are built for several
//! systems without Node on each one, with the same site everywhere.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const WASM_TARGET: &str = "wasm32-unknown-unknown";
/// WebAssembly instructions that the module uses on top of the base set: SIMD (the pixel and copy loops are
/// vectorized: about 20% faster on an application that draws a lot) and bulk memory copies. All
/// current browsers have them (Chrome 91, Firefox 89, Safari 16.4); the `justfile` (`build-wasm`) gives the same ones.
const WASM_FEATURES: &str = "-C target-feature=+simd128,+bulk-memory";

/// Name of the npm program. On Windows, Node installs `npm.cmd` (no `npm.exe`): shells
/// find it thanks to `PATHEXT`, but `Command` creates the process directly and only tries
/// `.exe`. `cfg!` here refers to the machine that runs this script (the host), which is also the one where
/// npm runs, even when compiling for another target.
const NPM: &str = if cfg!(windows) { "npm.cmd" } else { "npm" };

fn npm() -> Command {
    Command::new(NPM)
}

/// Runs a command and returns a readable error if it is missing or fails.
fn run(command: &mut Command, what: &str, hint: &str) -> Result<(), String> {
    let status = command
        .status()
        .map_err(|e| format!("cannot run {what} ({e}). {hint}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what} failed ({status}). {hint}"))
    }
}

/// Copies the folder `from` into `to`, skipping `node_modules` and `dist`: the site is built
/// in the build folder, never in the source tree (cargo forbids it and `cargo install`
/// from the registry depends on it).
fn copy_site_sources(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        if name == "node_modules" || name == "dist" {
            continue;
        }
        let target = to.join(&name);
        if entry.path().is_dir() {
            copy_site_sources(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target).map_err(|e| format!("{}: {e}", target.display()))?;
        }
    }
    Ok(())
}

/// Empties `dir` while keeping `node_modules` (which is costly to rebuild); does nothing if `dir` does not exist.
fn clean_except_node_modules(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name() == "node_modules" {
            continue;
        }
        let path = entry.path();
        let _ = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
    }
}

fn build_wasm(manifest: &Path, out: &Path) -> Result<PathBuf, String> {
    run(
        Command::new("rustup").args(["target", "add", WASM_TARGET]),
        "`rustup target add wasm32-unknown-unknown`",
        "Rustup is required to install the WebAssembly target (https://rustup.rs).",
    )?;
    let target_dir = out.join("wasm-target");
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = Command::new(cargo);
    command
        .current_dir(manifest)
        .args([
            "build",
            "--lib",
            "--profile",
            "wasm",
            "--no-default-features",
        ])
        .args(["--features", "wasm", "--target", WASM_TARGET])
        .arg("--target-dir")
        .arg(&target_dir);
    let own = env::var("RUSTFLAGS").unwrap_or_default();
    command.env("RUSTFLAGS", format!("{own} {WASM_FEATURES}"));
    // The nested cargo must not inherit what cargo set for this build script.
    for (key, _) in env::vars() {
        if key.starts_with("CARGO_FEATURE_")
            || key.starts_with("CARGO_CFG_")
            || key == "CARGO_ENCODED_RUSTFLAGS"
        {
            command.env_remove(key);
        }
    }
    run(
        &mut command,
        "the WebAssembly module build",
        "See the cargo message above.",
    )?;
    Ok(target_dir
        .join(WASM_TARGET)
        .join("wasm")
        .join("nwasabi.wasm"))
}

/// The npm workspaces the site needs: @nwasabi/js, then the interface that uses it.
const SITE_WORKSPACES: [&str; 2] = ["packages/js", "web"];

/// Writes to `to` the root `package.json`, keeping only the site's workspaces. The full
/// `package-lock.json` stays valid: npm accepts a lock file that describes
/// more workspaces than the ones declared.
fn write_site_workspace(from: &Path, to: &Path) -> Result<(), String> {
    let text = fs::read_to_string(from).map_err(|e| format!("{}: {e}", from.display()))?;
    let mut manifest: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", from.display()))?;
    manifest["workspaces"] = serde_json::json!(SITE_WORKSPACES);
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    fs::write(to, text + "\n").map_err(|e| format!("{}: {e}", to.display()))
}

fn build_site(manifest: &Path, out: &Path, wasm: &Path, dist: &Path) -> Result<(), String> {
    let hint = "Install Node.js (https://nodejs.org) or set NWASABI_NO_WEB=1 to build without the web interface.";
    // Working copy of the npm workspaces (root, packages and site): npm packages are installed here,
    // not in the source tree.
    let work = out.join("web-src");
    fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    fs::copy(
        manifest.join("package-lock.json"),
        work.join("package-lock.json"),
    )
    .map_err(|e| format!("package-lock.json: {e}"))?;
    write_site_workspace(&manifest.join("package.json"), &work.join("package.json"))?;
    // The site only uses @nwasabi/js: the other workspaces (documentation, the @nwasabi/wasm package)
    // are not in the package published on crates.io and are not needed.
    // The previous copy may contain files that no longer exist in the sources (renamed, deleted):
    // it would be built with them. So we start again from clean sources, keeping `node_modules`.
    for dir in SITE_WORKSPACES {
        clean_except_node_modules(&work.join(dir));
        copy_site_sources(&manifest.join(dir), &work.join(dir))?;
    }
    let _ = fs::remove_dir_all(work.join("assets"));
    // The interface icons and logo (`Icon.vue`, `Logo.vue` and `index.html` read them at this relative location).
    copy_site_sources(&manifest.join("assets/icons"), &work.join("assets/icons"))?;
    copy_site_sources(&manifest.join("assets/logo"), &work.join("assets/logo"))?;
    if !work.join("node_modules").exists() {
        run(
            npm()
                .args(["ci", "--no-audit", "--no-fund"])
                .current_dir(&work),
            "`npm ci`",
            hint,
        )?;
    }
    run(
        npm()
            .args(["run", "build", "-w", "@nwasabi/js"])
            .current_dir(&work),
        "`npm run build -w @nwasabi/js`",
        hint,
    )?;
    run(
        npm()
            .args(["run", "build", "-w", "nwasabi-web"])
            .current_dir(&work)
            .env("NWASABI_WASM", wasm)
            .env("NWASABI_WEB_OUT", dist),
        "`npm run build -w nwasabi-web`",
        hint,
    )
}

/// Page served when the interface is not built (`NWASABI_NO_WEB=1`).
fn placeholder(dist: &Path) -> Result<(), String> {
    fs::create_dir_all(dist).map_err(|e| e.to_string())?;
    let page = "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>Nwasabi</title>\
        <body style=\"font-family:sans-serif;max-width:40em;margin:2em auto;padding:0 1em\">\
        <h1>nwasabi</h1><p>This server was built without the web interface (<code>NWASABI_NO_WEB=1</code>).</p>\
        <p>To include it, install Node.js and rebuild without this variable. \
        The <code>nwasabi-cli</code> tool lets you try everything on the command line.</p>";
    fs::write(dist.join("index.html"), page).map_err(|e| e.to_string())
}

fn main() {
    println!("cargo:rerun-if-env-changed=NWASABI_NO_WEB");
    // Text of the site's "i" window (see `web/vite.config.ts`): changing it rebuilds the site.
    for name in ["NWASABI_INFO", "NWASABI_INFO_FILE", "NWASABI_INFO_TITLE"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    if let Ok(path) = std::env::var("NWASABI_INFO_FILE") {
        println!("cargo:rerun-if-changed={path}");
    }
    // Without the `serve` feature (CLI, WebAssembly, core tests) there is nothing to build.
    if env::var_os("CARGO_FEATURE_SERVE").is_none() {
        println!(
            "cargo:rustc-env=NWASABI_WEB_DIST={}",
            env::var("OUT_DIR").unwrap_or_default()
        );
        return;
    }
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    println!("cargo:rerun-if-env-changed=NWASABI_WEB_DIR");
    if let Some(dir) = env::var_os("NWASABI_WEB_DIR").filter(|v| !v.is_empty()) {
        let dir = manifest.join(dir); // a relative path is read from the repository root
        if !dir.join("index.html").is_file() {
            eprintln!(
                "\nerror: NWASABI_WEB_DIR={} does not contain a built site (index.html missing)\n",
                dir.display()
            );
            std::process::exit(1);
        }
        println!("cargo:rerun-if-changed={}", dir.display());
        println!("cargo:rustc-env=NWASABI_WEB_DIST={}", dir.display());
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let dist = out.join("web-dist");
    println!("cargo:rustc-env=NWASABI_WEB_DIST={}", dist.display());

    // What must trigger the build again: the core (so the wasm) and the site sources.
    for path in [
        "src",
        "web/src",
        "web/index.html",
        "web/vite.config.ts",
        "web/tsconfig.json",
        "assets/icons",
        "assets/logo",
        "web/package.json",
        "packages/js/src",
        "packages/js/package.json",
        "packages/js/tsconfig.json",
        "package.json",
        "package-lock.json",
        "Cargo.toml",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }

    let result = if env::var_os("NWASABI_NO_WEB").is_some_and(|v| v != "0") {
        placeholder(&dist)
    } else {
        build_wasm(&manifest, &out).and_then(|wasm| build_site(&manifest, &out, &wasm, &dist))
    };
    if let Err(message) = result {
        eprintln!("\nerror: {message}\n");
        std::process::exit(1);
    }
}
