//! Construit le site web que le serveur `nwasabi` embarque (feature `serve` seulement).
//!
//! Trois étapes, toutes dans le dossier de compilation (`OUT_DIR`), jamais dans l'arbre source :
//! 1. s'assurer que la cible `wasm32-unknown-unknown` est installée (`rustup target add`) ;
//! 2. compiler le module WebAssembly de nwasabi avec un `cargo` imbriqué (dossier de cibles à part,
//!    sinon le verrou de cargo bloquerait) ;
//! 3. construire avec Node (`npm ci`, puis `@nwasabi/js` en TypeScript, puis l'interface Vue de `web/`)
//!    sur une copie des workspaces npm du site (`package.json` allégé, `packages/js`, `web`) placée dans `OUT_DIR`.
//!
//! Les chemins sont décidés ici puis donnés aux outils : à Vite par `NWASABI_WASM` et
//! `NWASABI_WEB_OUT`, au reste de la compilation par `NWASABI_WEB_DIST` (lu par `rust-embed`).
//!
//! `NWASABI_NO_WEB=1` saute tout cela : le serveur ne contient alors qu'une page qui explique
//! comment construire l'interface (utile pour compiler sans Node).
//!
//! `NWASABI_WEB_DIR=dossier` saute aussi tout cela, mais embarque un site **déjà construit** (par exemple
//! `web/dist` après `just build-emulator`) : c'est ainsi que les binaires des releases sont compilés pour plusieurs
//! systèmes sans Node sur chacun, avec le même site partout.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const WASM_TARGET: &str = "wasm32-unknown-unknown";
/// Instructions WebAssembly que le module utilise en plus de la base : SIMD (les boucles de pixels et de copies sont
/// vectorisées : environ 20 % de plus sur une application qui dessine beaucoup) et copies mémoire en bloc. Tous les
/// navigateurs actuels les ont (Chrome 91, Firefox 89, Safari 16.4) ; le `justfile` (`build-wasm`) donne les mêmes.
const WASM_FEATURES: &str = "-C target-feature=+simd128,+bulk-memory";

/// Nom du programme npm. Sous Windows, Node installe `npm.cmd` (pas de `npm.exe`) : les interpréteurs de
/// commandes le trouvent grâce à `PATHEXT`, mais `Command` crée le processus directement et n'essaie
/// que `.exe`. `cfg!` désigne ici la machine qui exécute ce script (l'hôte), qui est aussi celle où
/// tourne npm, même quand on compile pour une autre cible.
const NPM: &str = if cfg!(windows) { "npm.cmd" } else { "npm" };

fn npm() -> Command {
    Command::new(NPM)
}

/// Lance une commande et rend une erreur lisible si elle manque ou échoue.
fn run(command: &mut Command, what: &str, hint: &str) -> Result<(), String> {
    let status = command
        .status()
        .map_err(|e| format!("impossible de lancer {what} ({e}). {hint}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what} a échoué ({status}). {hint}"))
    }
}

/// Copie le dossier `from` dans `to` en sautant `node_modules` et `dist` : le site se construit
/// dans le dossier de compilation, jamais dans l'arbre source (cargo l'interdit et `cargo install`
/// depuis le registre en dépend).
fn copy_site_sources(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{} : {e}", to.display()))?;
    for entry in fs::read_dir(from).map_err(|e| format!("{} : {e}", from.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        if name == "node_modules" || name == "dist" {
            continue;
        }
        let target = to.join(&name);
        if entry.path().is_dir() {
            copy_site_sources(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target).map_err(|e| format!("{} : {e}", target.display()))?;
        }
    }
    Ok(())
}

/// Vide `dir` en gardant `node_modules` (qui coûte cher à reconstruire) ; sans effet si `dir` n'existe pas.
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
        "« rustup target add wasm32-unknown-unknown »",
        "Rustup est nécessaire pour installer la cible WebAssembly (https://rustup.rs).",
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
    // Le cargo imbriqué ne doit pas hériter de ce que cargo a réglé pour ce script de compilation.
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
        "la compilation du module WebAssembly",
        "Voir le message de cargo ci-dessus.",
    )?;
    Ok(target_dir
        .join(WASM_TARGET)
        .join("wasm")
        .join("nwasabi.wasm"))
}

/// Les workspaces npm dont le site a besoin : @nwasabi/js, puis l'interface qui l'utilise.
const SITE_WORKSPACES: [&str; 2] = ["packages/js", "web"];

/// Écrit dans `to` le `package.json` de la racine en ne gardant que les workspaces du site. Le
/// `package-lock.json` complet reste valable : npm accepte un fichier de verrouillage qui décrit
/// plus de workspaces que ceux déclarés.
fn write_site_workspace(from: &Path, to: &Path) -> Result<(), String> {
    let text = fs::read_to_string(from).map_err(|e| format!("{} : {e}", from.display()))?;
    let mut manifest: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{} : {e}", from.display()))?;
    manifest["workspaces"] = serde_json::json!(SITE_WORKSPACES);
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    fs::write(to, text + "\n").map_err(|e| format!("{} : {e}", to.display()))
}

fn build_site(manifest: &Path, out: &Path, wasm: &Path, dist: &Path) -> Result<(), String> {
    let hint = "Installer Node.js (https://nodejs.org) ou définir NWASABI_NO_WEB=1 pour compiler sans l'interface web.";
    // Copie de travail des workspaces npm (racine, paquets et site) : les paquets npm s'installent ici,
    // pas dans l'arbre source.
    let work = out.join("web-src");
    fs::create_dir_all(&work).map_err(|e| format!("{} : {e}", work.display()))?;
    fs::copy(
        manifest.join("package-lock.json"),
        work.join("package-lock.json"),
    )
    .map_err(|e| format!("package-lock.json : {e}"))?;
    write_site_workspace(&manifest.join("package.json"), &work.join("package.json"))?;
    // Le site n'utilise que @nwasabi/js : les autres workspaces (documentation, paquet @nwasabi/wasm)
    // ne sont pas dans le paquet publié sur crates.io et ne sont pas nécessaires.
    // La copie précédente peut contenir des fichiers qui n'existent plus dans les sources (renommés, supprimés) :
    // elle serait bâtie avec eux. On repart donc de sources propres, en gardant `node_modules`.
    for dir in SITE_WORKSPACES {
        clean_except_node_modules(&work.join(dir));
        copy_site_sources(&manifest.join(dir), &work.join(dir))?;
    }
    let _ = fs::remove_dir_all(work.join("assets"));
    // Les icônes et le logo de l'interface (`Icon.vue`, `Logo.vue` et `index.html` les lisent à cet emplacement relatif).
    copy_site_sources(&manifest.join("assets/icons"), &work.join("assets/icons"))?;
    copy_site_sources(&manifest.join("assets/logo"), &work.join("assets/logo"))?;
    if !work.join("node_modules").exists() {
        run(
            npm()
                .args(["ci", "--no-audit", "--no-fund"])
                .current_dir(&work),
            "« npm ci »",
            hint,
        )?;
    }
    run(
        npm()
            .args(["run", "build", "-w", "@nwasabi/js"])
            .current_dir(&work),
        "« npm run build -w @nwasabi/js »",
        hint,
    )?;
    run(
        npm()
            .args(["run", "build", "-w", "nwasabi-web"])
            .current_dir(&work)
            .env("NWASABI_WASM", wasm)
            .env("NWASABI_WEB_OUT", dist),
        "« npm run build -w nwasabi-web »",
        hint,
    )
}

/// Page servie quand l'interface n'est pas construite (`NWASABI_NO_WEB=1`).
fn placeholder(dist: &Path) -> Result<(), String> {
    fs::create_dir_all(dist).map_err(|e| e.to_string())?;
    let page = "<!doctype html><html lang=\"fr\"><meta charset=\"utf-8\"><title>Nwasabi</title>\
        <body style=\"font-family:sans-serif;max-width:40em;margin:2em auto;padding:0 1em\">\
        <h1>nwasabi</h1><p>Ce serveur a été compilé sans l'interface web (<code>NWASABI_NO_WEB=1</code>).</p>\
        <p>Pour l'inclure, installer Node.js puis recompiler sans cette variable. \
        L'outil <code>nwasabi-cli</code> permet de tout essayer en ligne de commande.</p>";
    fs::write(dist.join("index.html"), page).map_err(|e| e.to_string())
}

fn main() {
    println!("cargo:rerun-if-env-changed=NWASABI_NO_WEB");
    // Texte de la fenêtre « i » du site (voir `web/vite.config.ts`) : le changer refait le site.
    for name in ["NWASABI_INFO", "NWASABI_INFO_FILE", "NWASABI_INFO_TITLE"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    if let Ok(path) = std::env::var("NWASABI_INFO_FILE") {
        println!("cargo:rerun-if-changed={path}");
    }
    // Sans la feature `serve` (CLI, WebAssembly, tests du cœur) il n'y a rien à construire.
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
        let dir = manifest.join(dir); // un chemin relatif se lit depuis la racine du dépôt
        if !dir.join("index.html").is_file() {
            eprintln!(
                "\nerreur : NWASABI_WEB_DIR={} ne contient pas de site construit (index.html absent)\n",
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

    // Ce qui doit relancer la construction : le cœur (donc le wasm) et les sources du site.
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
        eprintln!("\nerreur : {message}\n");
        std::process::exit(1);
    }
}
