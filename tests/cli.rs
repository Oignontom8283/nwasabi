//! Le binaire `nwasabi-cli`, lancé comme le ferait un script.

#![cfg(feature = "cli")]

mod support;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use assert_cmd::cargo::cargo_bin_cmd;
use nwasabi::json::{self, Value};
use predicates::str::contains;
use tempfile::TempDir;

/// Le binaire `nwasabi-cli`, prêt à recevoir ses arguments et ses vérifications (`assert_cmd`).
fn cmd() -> assert_cmd::Command {
    cargo_bin_cmd!("nwasabi-cli")
}

fn cli(args: &[&str]) -> Output {
    cmd().args(args).output().expect("lancement de nwasabi-cli")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

/// Dossier de travail propre à un test, effacé à la fin du test.
fn workdir(name: &str) -> TempDir {
    tempfile::Builder::new()
        .prefix(&format!("nwasabi-cli-{name}-"))
        .tempdir()
        .unwrap()
}

fn corpus_file(prefix: &str) -> Option<PathBuf> {
    std::fs::read_dir(support::corpus_dir()?)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(prefix))
        })
}

#[test]
fn usage_and_exit_codes() {
    cmd()
        .arg("help")
        .assert()
        .success()
        .stdout(contains("session"));
    cmd().assert().code(2);
    cmd().arg("nimporte").assert().code(2);
    // Un argument obligatoire manquant est un mauvais usage (code 2), pas une erreur d'exécution.
    cmd().arg("run").assert().code(2);
    cmd()
        .args(["run", "a.nwa", "--model", "n9999"])
        .assert()
        .code(2);
    cmd().args(["run", "/inexistant.nwa"]).assert().code(1);
}

#[test]
fn keys_are_listed_as_json() {
    let out = cli(&["keys", "--json"]);
    let v = json::parse(stdout(&out).trim()).unwrap();
    let keys = v.get("keys").and_then(Value::as_array).unwrap();
    assert_eq!(keys.len(), 46);
    assert_eq!(keys[4].get("name").and_then(Value::as_str), Some("ok"));
}

#[test]
fn a_filesystem_image_can_be_edited_from_the_command_line() {
    let dir = workdir("fs");
    let image = dir.path().join("storage.bin");
    let image = image.to_str().unwrap();
    assert!(
        cli(&["fs", "--image", image, "write", "a.py", "--text", "hello"])
            .status
            .success()
    );
    assert!(
        cli(&["fs", "--image", image, "write", "b.txt", "--text", "xyz"])
            .status
            .success()
    );
    let list = cli(&["fs", "--image", image, "list", "--json"]);
    let v = json::parse(stdout(&list).trim()).unwrap();
    assert_eq!(v.get("files").and_then(Value::as_array).unwrap().len(), 2);
    assert_eq!(std::fs::metadata(image).unwrap().len(), 0xa800);

    let read = cli(&["fs", "--image", image, "read", "a.py"]);
    assert_eq!(read.stdout, b"hello");
    assert!(
        cli(&["fs", "--image", image, "rename", "a.py", "c.py"])
            .status
            .success()
    );
    assert!(
        cli(&["fs", "--image", image, "remove", "b.txt"])
            .status
            .success()
    );
    let stats = cli(&["fs", "--image", image, "stats", "--json"]);
    let v = json::parse(stdout(&stats).trim()).unwrap();
    assert_eq!(v.get("records").and_then(Value::as_i64), Some(1));

    let bad = cli(&["fs", "--image", image, "remove", "absent.py"]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("introuvable"));
}

#[test]
fn session_talks_json_lines_over_stdio() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_nwasabi-cli"))
        .args(["session", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            concat!(
                "{\"cmd\":\"new\",\"model\":\"n0120\",\"id\":1}\n",
                "\n",
                "{\"cmd\":\"settings_set\",\"name\":\"device_name\",\"value\":\"Test\"}\n",
                "{\"cmd\":\"inspect\"}\n",
                "pas du json\n",
                "{\"cmd\":\"quit\"}\n",
                "{\"cmd\":\"help\"}\n",
            )
            .as_bytes(),
        )
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let lines: Vec<String> = stdout(&out).lines().map(str::to_owned).collect();
    assert_eq!(lines.len(), 4, "« quit » arrête la session : {lines:?}");
    let first = json::parse(&lines[0]).unwrap();
    assert_eq!(first.get("id").and_then(Value::as_i64), Some(1));
    assert_eq!(first.get("model").and_then(Value::as_str), Some("N0120"));
    let inspect = json::parse(&lines[2]).unwrap();
    let st = inspect.get("structures").unwrap();
    assert_eq!(st.get("device_name").and_then(Value::as_str), Some("Test"));
    assert_eq!(
        st.get("sram_base").and_then(Value::as_i64),
        Some(0x2400_0000)
    );
    assert!(lines[3].contains("\"ok\":false"));
}

#[test]
fn run_is_deterministic_and_matches_the_reference_screen() {
    let Some(app) = corpus_file("mandelbrot") else {
        return support::skip_without_corpus();
    };
    let app = app.to_str().unwrap();
    let args = ["run", app, "--instructions", "100000000", "--json"];
    let (a, b) = (cli(&args), cli(&args));
    assert_eq!(a.status.code(), Some(0));
    assert_eq!(a.stdout, b.stdout, "deux exécutions, mêmes octets");
    let v = json::parse(stdout(&a).trim()).unwrap();
    // Même empreinte que tests/golden/screens.tsv.
    assert_eq!(
        v.get("screen_crc32").and_then(Value::as_str),
        Some("8876b506")
    );

    let dir = workdir("shot");
    let png = dir.path().join("mandelbrot.png");
    let shot = cli(&[
        "run",
        app,
        "--instructions",
        "100000000",
        "--screenshot",
        png.to_str().unwrap(),
    ]);
    assert!(shot.status.success());
    assert_eq!(&std::fs::read(&png).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
}

#[test]
fn the_frequency_option_scales_the_virtual_time() {
    let Some(app) = corpus_file("mandelbrot") else {
        return support::skip_without_corpus();
    };
    let app = app.to_str().unwrap();
    let time = |extra: &[&str]| {
        let mut args = vec!["run", app, "--instructions", "19200000", "--json"];
        args.extend_from_slice(extra);
        let out = cli(&args);
        assert_eq!(out.status.code(), Some(0));
        let v = json::parse(stdout(&out).trim()).unwrap();
        v.get("time_ms").and_then(Value::as_u64).unwrap()
    };
    // 19,2 millions d'instructions : 100 ms à 192 MHz (la fréquence du N0110), 200 ms à 96 MHz.
    assert_eq!(time(&[]), 100);
    assert_eq!(time(&["--mhz", "96"]), 200);
}

#[test]
fn link_and_inspect_describe_an_application() {
    let Some(app) = corpus_file("conway-1.2.3") else {
        return support::skip_without_corpus();
    };
    let app = app.to_str().unwrap();
    let linked = cli(&["link", app, "--map", "--json"]);
    let v = json::parse(stdout(&linked).trim()).unwrap();
    assert_eq!(v.get("name").and_then(Value::as_str), Some("Conway"));
    let symbols = v.get("symbols").and_then(Value::as_array).unwrap();
    assert!(
        symbols
            .iter()
            .any(|s| s.get("name").and_then(Value::as_str) == Some("_start"))
    );
    assert!(
        !v.get("sections")
            .and_then(Value::as_array)
            .unwrap()
            .is_empty()
    );

    let inspect = cli(&["inspect", app]);
    let v = json::parse(stdout(&inspect).trim()).unwrap();
    assert_eq!(
        v.get("app")
            .and_then(|a| a.get("name"))
            .and_then(Value::as_str),
        Some("Conway")
    );
}

#[test]
fn survey_reports_every_application() {
    let Some(app) = corpus_file("sierpinski") else {
        return support::skip_without_corpus();
    };
    let out = cli(&[
        "survey",
        app.to_str().unwrap(),
        "--instructions",
        "2000000",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(0));
    let v = json::parse(stdout(&out).trim()).unwrap();
    let apps = v.get("apps").and_then(Value::as_array).unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(
        apps[0].get("app").and_then(Value::as_str),
        Some("sierpinski.nwa")
    );
}

fn nmk_fixture(name: &str) -> String {
    format!("{}/tests/nmk/{name}.nmk", env!("CARGO_MANIFEST_DIR"))
}

fn app_fixture() -> String {
    format!("{}/tests/apps/bin/integer.nwa", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn keys_prints_a_mapping_completed_by_the_default() {
    let text = cli(&["keys", "--nmk", &nmk_fixture("wasd")]);
    assert!(text.status.success());
    let text = stdout(&text);
    assert!(text.contains("mapping : Jeu"), "{text}");
    assert!(
        text.contains("KeyQ") && text.contains("shift + alpha"),
        "{text}"
    );
    assert!(
        text.contains("swipe_right") && text.contains("tant que le doigt reste posé"),
        "{text}"
    );

    let json = cli(&["keys", "--nmk", &nmk_fixture("wasd"), "--json"]);
    let v = json::parse(stdout(&json).trim()).unwrap();
    assert_eq!(v["keyboard"]["KeyW"][0], "up");
    assert_eq!(v["touch"]["long_press_ms"], 400);
}

#[test]
fn an_invalid_mapping_is_reported_with_its_location() {
    let out = cli(&["keys", "--nmk", &nmk_fixture("error_unknown_calc_key")]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("keyboard.KeyW") && err.contains("haut"),
        "{err}"
    );
}

#[test]
fn press_accepts_a_host_key_through_the_mapping() {
    let app = app_fixture();
    let ok = cli(&[
        "run",
        &app,
        "--nmk",
        &nmk_fixture("wasd"),
        "--press",
        "KeyQ",
        "--press",
        "ok",
    ]);
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let unknown = cli(&[
        "run",
        &app,
        "--nmk",
        &nmk_fixture("wasd"),
        "--press",
        "KeyZ",
    ]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("KeyZ"));
    // Sans mapping, un nom de touche de l'ordinateur reste une touche inconnue.
    let without = cli(&["run", &app, "--press", "KeyQ"]);
    assert_eq!(without.status.code(), Some(1));
}

/// Empreinte de l'écran de `keys.nwa` après quelques images, avec les arguments donnés en plus.
fn keys_screen(extra: &[&str]) -> String {
    let app = format!("{}/tests/apps/bin/keys.nwa", env!("CARGO_MANIFEST_DIR"));
    let mut args = vec!["run", &app, "--frames", "4", "--json"];
    args.extend_from_slice(extra);
    let out = cli(&args);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = json::parse(stdout(&out).trim()).unwrap();
    v["screen_crc32"].as_str().unwrap().to_owned()
}

#[test]
fn a_mapped_host_key_reaches_the_application() {
    let nmk = nmk_fixture("wasd");
    let idle = keys_screen(&[]);
    let up = keys_screen(&["--press", "up"]);
    assert_ne!(idle, up, "la touche haut change l'écran");
    // Position W du clavier → haut, avec le mapping de jeu.
    assert_eq!(keys_screen(&["--nmk", &nmk, "--press", "KeyW"]), up);
    assert_ne!(keys_screen(&["--nmk", &nmk, "--press", "KeyA"]), up);
    // Une combinaison (shift + alpha) n'est aucune des touches de l'application : écran noir comme au repos.
    assert_eq!(keys_screen(&["--nmk", &nmk, "--press", "KeyQ"]), idle);
}

#[test]
fn nfs_and_nds_files_go_through_the_cli() {
    let dir = workdir("formats");
    let app = format!("{}/tests/apps/bin/keys.nwa", env!("CARGO_MANIFEST_DIR"));
    let (nfs, nds) = (dir.path().join("files.nfs"), dir.path().join("state.nds"));
    std::fs::write(
        &nfs,
        r#"{"nfs":1,"files":[{"name":"hello.py","content":"cHJpbnQoMSk="}]}"#,
    )
    .unwrap();

    // Charge des fichiers, exécute, enregistre l'état puis les fichiers.
    let saved_nfs = dir.path().join("saved.nfs");
    let out = cli(&[
        "run",
        &app,
        "--frames",
        "3",
        "--nfs",
        nfs.to_str().unwrap(),
        "--save-nds",
        nds.to_str().unwrap(),
        "--save-nfs",
        saved_nfs.to_str().unwrap(),
        "--json",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let saved: Value = json::parse(&std::fs::read_to_string(&saved_nfs).unwrap()).unwrap();
    assert_eq!(saved["files"][0]["name"], "hello.py");

    // Reprend l'état : sans application en argument, et le temps continue où il s'était arrêté.
    let first = json::parse(stdout(&out).trim()).unwrap();
    let resumed = cli(&[
        "run",
        "--nds",
        nds.to_str().unwrap(),
        "--frames",
        "2",
        "--json",
    ]);
    assert!(
        resumed.status.success(),
        "{}",
        String::from_utf8_lossy(&resumed.stderr)
    );
    let second = json::parse(stdout(&resumed).trim()).unwrap();
    assert!(second["time_ms"].as_u64() > first["time_ms"].as_u64());

    // Sans --nds ni application : erreur d'usage.
    assert_eq!(cli(&["run"]).status.code(), Some(2));
}

#[test]
fn links_in_json_files_are_followed_relative_to_the_file() {
    let dir = workdir("links");
    let bin = format!("{}/tests/apps/bin", env!("CARGO_MANIFEST_DIR"));
    let app = format!("{bin}/keys.nwa");
    // Un .nfs dont un contenu est un fichier voisin (l'autre, ses octets derrière base64:), et un .nds dont
    // l'application est un lien.
    std::fs::write(dir.path().join("hello.py"), "print(1)").unwrap();
    let nfs = dir.path().join("files.nfs");
    std::fs::write(
        &nfs,
        r#"{"nfs":1,"files":[{"name":"hello.py","content":"link:hello.py"},{"name":"two.py","content":"base64:cHJpbnQoMik="}]}"#,
    )
    .unwrap();
    let saved_nfs = dir.path().join("saved.nfs");
    let nds = dir.path().join("state.nds");
    let out = cli(&[
        "run",
        &app,
        "--frames",
        "1",
        "--nfs",
        nfs.to_str().unwrap(),
        "--save-nfs",
        saved_nfs.to_str().unwrap(),
        "--save-nds",
        nds.to_str().unwrap(),
        "--json",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let saved: Value = json::parse(&std::fs::read_to_string(&saved_nfs).unwrap()).unwrap();
    assert_eq!(
        saved["files"][0]["content"],
        json::base64_encode(b"print(1)")
    );
    assert_eq!(
        saved["files"][1]["content"],
        json::base64_encode(b"print(2)")
    );

    let mut state: Value = json::parse(&std::fs::read_to_string(&nds).unwrap()).unwrap();
    state["app"]["nwa"] = Value::String(format!("link:{app}"));
    std::fs::write(&nds, state.to_string()).unwrap();
    let resumed = cli(&[
        "run",
        "--nds",
        nds.to_str().unwrap(),
        "--frames",
        "1",
        "--json",
    ]);
    assert!(
        resumed.status.success(),
        "{}",
        String::from_utf8_lossy(&resumed.stderr)
    );

    // Un lien vers un fichier absent : erreur qui nomme le fichier JSON et le lien.
    std::fs::write(
        &nfs,
        r#"{"nfs":1,"files":[{"name":"a.py","content":"link:absent.py"}]}"#,
    )
    .unwrap();
    let failed = cli(&["run", &app, "--frames", "1", "--nfs", nfs.to_str().unwrap()]);
    assert!(!failed.status.success());
    let message = String::from_utf8_lossy(&failed.stderr);
    assert!(
        message.contains("files.nfs") && message.contains("absent.py"),
        "{message}"
    );
}

#[test]
fn fs_export_and_import_use_the_nfs_format() {
    let dir = workdir("fs-nfs");
    let image = dir.path().join("image.bin");
    let image = image.to_str().unwrap();
    assert!(
        cli(&[
            "fs", "--image", image, "write", "a.py", "--text", "print(1)"
        ])
        .status
        .success()
    );
    let nfs = dir.path().join("all.nfs");
    assert!(
        cli(&["fs", "--image", image, "export", nfs.to_str().unwrap()])
            .status
            .success()
    );
    let document: Value = json::parse(&std::fs::read_to_string(&nfs).unwrap()).unwrap();
    assert_eq!(document["files"][0]["name"], "a.py");

    let other = dir.path().join("other.bin");
    let other = other.to_str().unwrap();
    assert!(
        cli(&["fs", "--image", other, "write", "old.py", "--text", "x"])
            .status
            .success()
    );
    assert!(
        cli(&["fs", "--image", other, "import", nfs.to_str().unwrap()])
            .status
            .success()
    );
    let list = cli(&["fs", "--image", other, "list", "--json"]);
    let names = stdout(&list);
    assert!(
        names.contains("a.py") && !names.contains("old.py"),
        "{names}"
    );
    assert!(
        cli(&[
            "fs",
            "--image",
            other,
            "import",
            nfs.to_str().unwrap(),
            "--keep"
        ])
        .status
        .success()
    );
}

// ---- enregistrer et rejouer -------------------------------------------------------------------------------------

fn test_app(name: &str) -> String {
    format!("{}/tests/apps/bin/{name}.nwa", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn a_run_is_recorded_and_replays_identically() {
    let dir = workdir("replay-run");
    let recording = dir.path().join("keys.nrp");
    let recorded = cli(&[
        "run",
        &test_app("keys"),
        "--press",
        "ok",
        "--frames",
        "6",
        "--record",
        recording.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(
        recorded.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&recorded.stderr)
    );

    let replayed = cli(&["replay", recording.to_str().unwrap(), &test_app("keys")]);
    assert_eq!(replayed.status.code(), Some(0), "{}", stdout(&replayed));
    assert!(
        stdout(&replayed).contains("0 différence"),
        "{}",
        stdout(&replayed)
    );

    // Une autre application ne donne pas la même chose : code 4, avec l'endroit de la différence.
    let other = cli(&[
        "replay",
        recording.to_str().unwrap(),
        &test_app("integer"),
        "--json",
    ]);
    assert_eq!(other.status.code(), Some(4), "{}", stdout(&other));
    let report = json::parse(&stdout(&other)).unwrap();
    assert!(!report["mismatches"].as_array().unwrap().is_empty());
    assert!(
        report["warnings"][0]
            .as_str()
            .unwrap()
            .contains("n'est pas celle")
    );
}

#[test]
fn a_session_is_recorded_with_its_keys_and_time() {
    let dir = workdir("replay-session");
    let recording = dir.path().join("session.nrp");
    let app = std::fs::read(test_app("keys")).unwrap();
    let nwa = json::base64_encode(&app);
    let script = format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n",
        format_args!(r#"{{"cmd":"load","nwa":"{nwa}"}}"#),
        r#"{"cmd":"run","frames":2}"#,
        r#"{"cmd":"key","key":"left","action":"press"}"#,
        r#"{"cmd":"run","frames":4}"#,
        r#"{"cmd":"cpu"}"#,
        r#"{"cmd":"screen"}"#,
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_nwasabi-cli"))
        .args(["session", "--record", recording.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(script.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());

    let document = json::parse(&std::fs::read_to_string(&recording).unwrap()).unwrap();
    let entries = document["entries"].as_array().unwrap();
    let commands: Vec<&str> = entries
        .iter()
        .map(|e| e["request"]["cmd"].as_str().unwrap())
        .collect();
    assert_eq!(
        commands,
        ["run", "key", "run", "screen"],
        "la lecture du processeur n'est pas enregistrée"
    );

    let replayed = cli(&["replay", recording.to_str().unwrap(), &test_app("keys")]);
    assert_eq!(replayed.status.code(), Some(0), "{}", stdout(&replayed));
}

#[test]
fn a_tampered_recording_is_detected() {
    let dir = workdir("replay-tamper");
    let recording = dir.path().join("keys.nrp");
    cli(&[
        "run",
        &test_app("keys"),
        "--frames",
        "3",
        "--record",
        recording.to_str().unwrap(),
    ]);
    let text = std::fs::read_to_string(&recording).unwrap();
    let doc = json::parse(&text).unwrap();
    let crc = doc["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|e| e["expect"]["crc32"].as_str().map(str::to_owned))
        .unwrap();
    std::fs::write(&recording, text.replace(&crc, "deadbeef")).unwrap();
    let replayed = cli(&["replay", recording.to_str().unwrap(), &test_app("keys")]);
    assert_eq!(replayed.status.code(), Some(4));
    assert!(
        stdout(&replayed).contains("deadbeef"),
        "{}",
        stdout(&replayed)
    );
}

#[test]
fn an_invalid_recording_is_refused() {
    let dir = workdir("replay-invalid");
    let bad = dir.path().join("bad.nrp");
    std::fs::write(&bad, r#"{"nfs":1}"#).unwrap();
    let out = cli(&["replay", bad.to_str().unwrap(), &test_app("keys")]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains(".nrp"));
}

// ---- données auxiliaires en flash et ELF -------------------------------------------------------------------------

#[test]
fn flash_pack_and_list_round_trip() {
    let dir = workdir("flash-pack");
    let (program, table) = (
        dir.path().join("programme.bin"),
        dir.path().join("table.bin"),
    );
    std::fs::write(&program, [1u8, 2, 3, 4, 5]).unwrap();
    std::fs::write(&table, [9u8; 16]).unwrap();
    let out = dir.path().join("aux.nfd");
    let packed = cli(&[
        "flash",
        "pack",
        "-o",
        out.to_str().unwrap(),
        "--active-slot",
        "a",
        &format!("0x90400000={}", program.display()),
        &format!("0x90260000={}", table.display()),
    ]);
    assert_eq!(
        packed.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&packed.stderr)
    );

    let listed = cli(&["flash", "list", out.to_str().unwrap(), "--json"]);
    assert_eq!(listed.status.code(), Some(0));
    let doc = json::parse(&stdout(&listed)).unwrap();
    assert_eq!(doc["active_slot"], "a");
    assert_eq!(doc["segments"].as_array().unwrap().len(), 2);
    assert_eq!(doc["segments"][0]["size"], 5);

    // Le fichier produit se charge avec une application.
    let run = cli(&[
        "run",
        &test_app("integer"),
        "--flash",
        out.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn flash_pack_refuses_overlaps_and_bad_addresses() {
    let dir = workdir("flash-bad");
    let file = dir.path().join("x.bin");
    std::fs::write(&file, [0u8; 32]).unwrap();
    let out = dir.path().join("bad.nfd");
    let f = file.display();
    for specs in [
        vec![format!("0x90400000={f}"), format!("0x90400010={f}")],
        vec![format!("0x20000000={f}")],
        vec![format!("pas-une-adresse={f}")],
        vec!["0x90400000".to_owned()],
    ] {
        let mut args = vec!["flash", "pack", "-o", out.to_str().unwrap()];
        args.extend(specs.iter().map(String::as_str));
        let result = cli(&args);
        assert_eq!(result.status.code(), Some(1), "{specs:?}");
        assert!(
            !out.exists(),
            "aucun fichier ne doit être écrit pour {specs:?}"
        );
    }
}

#[test]
fn link_can_write_the_elf_for_gdb() {
    let dir = workdir("elf");
    let elf = dir.path().join("debugme.elf");
    let linked = cli(&[
        "link",
        &test_app("debugme"),
        "--elf",
        elf.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(
        linked.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&linked.stderr)
    );
    let bytes = std::fs::read(&elf).unwrap();
    assert_eq!(&bytes[..4], b"\x7fELF");
    assert!(bytes.windows(9).any(|w| w == b"factorial"));
}
