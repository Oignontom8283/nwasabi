//! The JSON session protocol, end to end (without going through a binary).

mod support;

use nwasabi::json::{self, Value};
use nwasabi::session::Session;

fn ask(session: &mut Session, request: &str) -> Value {
    let reply = session.handle_line(request);
    json::parse(&reply).unwrap_or_else(|e| panic!("invalid reply ({e}): {reply}"))
}

fn ok(session: &mut Session, request: &str) -> Value {
    let reply = ask(session, request);
    assert_eq!(
        reply.get("ok"),
        Some(&Value::Bool(true)),
        "{request} -> {reply}"
    );
    reply
}

fn error(session: &mut Session, request: &str) -> String {
    let reply = ask(session, request);
    assert_eq!(
        reply.get("ok"),
        Some(&Value::Bool(false)),
        "{request} -> {reply}"
    );
    reply
        .get("error")
        .and_then(Value::as_str)
        .unwrap()
        .to_owned()
}

#[test]
fn errors_are_replies_not_failures_and_ids_are_echoed() {
    let mut s = Session::new();
    assert!(error(&mut s, "not json").contains("invalid JSON"));
    assert!(error(&mut s, r#"{"cmd":"unknown"}"#).contains("unknown command"));
    assert!(error(&mut s, r#"{"cmd":"fs_list"}"#).contains("no device"));
    assert!(error(&mut s, r#"{"nocmd":1}"#).contains("cmd"));
    let r = ask(&mut s, r#"{"cmd":"help","id":"abc"}"#);
    assert_eq!(r.get("id").and_then(Value::as_str), Some("abc"));
    assert!(r.get("commands").and_then(Value::as_array).unwrap().len() > 20);
}

#[test]
fn files_round_trip_through_the_protocol() {
    let mut s = Session::new();
    ok(&mut s, r#"{"cmd":"new","model":"n0110"}"#);
    ok(
        &mut s,
        r#"{"cmd":"fs_write","name":"a.py","python":true,"text":"print(1)","auto_import":true}"#,
    );
    ok(
        &mut s,
        r#"{"cmd":"fs_write","name":"b.txt","content":"AAEC"}"#,
    );
    let list = ok(&mut s, r#"{"cmd":"fs_list"}"#);
    let files = list.get("files").and_then(Value::as_array).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].get("kind").and_then(Value::as_str), Some("python"));
    assert_eq!(files[1].get("size").and_then(Value::as_i64), Some(3));

    let r = ok(&mut s, r#"{"cmd":"fs_read","name":"a.py","python":true}"#);
    assert_eq!(r.get("text").and_then(Value::as_str), Some("print(1)"));
    assert_eq!(r.get("auto_import"), Some(&Value::Bool(true)));
    let r = ok(&mut s, r#"{"cmd":"fs_read","name":"b.txt"}"#);
    assert_eq!(r.get("content").and_then(Value::as_str), Some("AAEC"));

    ok(&mut s, r#"{"cmd":"fs_rename","from":"b.txt","to":"c.txt"}"#);
    ok(&mut s, r#"{"cmd":"fs_remove","name":"a.py"}"#);
    assert!(error(&mut s, r#"{"cmd":"fs_remove","name":"a.py"}"#).contains("not found"));
    let stats = ok(&mut s, r#"{"cmd":"fs_stats"}"#);
    assert_eq!(stats.get("records").and_then(Value::as_i64), Some(1));
    assert_eq!(stats.get("total").and_then(Value::as_i64), Some(43008));
}

#[test]
fn settings_are_visible_in_the_memory_structures() {
    let mut s = Session::new();
    ok(&mut s, r#"{"cmd":"new"}"#);
    ok(
        &mut s,
        r#"{"cmd":"settings_set","name":"version","value":"27.0.1"}"#,
    );
    ok(
        &mut s,
        r#"{"cmd":"settings_set","name":"device_name","value":"My device"}"#,
    );
    ok(
        &mut s,
        r#"{"cmd":"settings_set","name":"battery","value":{"level":1,"voltage":3.5,"charging":true}}"#,
    );
    let inspect = ok(&mut s, r#"{"cmd":"inspect"}"#);
    let st = inspect.get("structures").unwrap();
    let kernel = st.get("kernel_header").unwrap();
    assert_eq!(
        kernel.get("software_version").and_then(Value::as_str),
        Some("27.0.1")
    );
    assert_eq!(kernel.get("valid"), Some(&Value::Bool(true)));
    assert_eq!(
        st.get("device_name").and_then(Value::as_str),
        Some("My device")
    );

    let got = ok(&mut s, r#"{"cmd":"settings_get"}"#);
    assert_eq!(
        got.get("battery")
            .and_then(|b| b.get("level"))
            .and_then(Value::as_i64),
        Some(1)
    );
    assert!(
        error(
            &mut s,
            r#"{"cmd":"settings_set","name":"serial_number","value":"short"}"#
        )
        .contains("serial_number")
    );
    assert!(error(&mut s, r#"{"cmd":"settings_set","name":"zzz","value":1}"#).contains("unknown"));
}

#[test]
fn memory_can_be_read_written_and_followed() {
    let mut s = Session::new();
    ok(&mut s, r#"{"cmd":"new"}"#);
    let cursor = ok(&mut s, r#"{"cmd":"changes","cursor":1000000}"#)
        .get("cursor")
        .and_then(Value::as_i64)
        .unwrap();
    ok(
        &mut s,
        r#"{"cmd":"memory_write","address":"0x20020000","hex":"deadbeef"}"#,
    );
    let r = ok(
        &mut s,
        r#"{"cmd":"memory_read","address":537001984,"length":4}"#,
    );
    assert_eq!(r.get("hex").and_then(Value::as_str), Some("deadbeef"));
    let changes = ok(&mut s, &format!(r#"{{"cmd":"changes","cursor":{cursor}}}"#));
    assert_eq!(
        changes
            .get("ranges")
            .and_then(Value::as_array)
            .unwrap()
            .len(),
        1
    );
    assert!(
        error(&mut s, r#"{"cmd":"memory_read","address":0,"length":4}"#)
            .contains("outside every region")
    );
    assert!(
        error(
            &mut s,
            r#"{"cmd":"memory_read","address":0,"length":99999999}"#
        )
        .contains("limited")
    );
    let regions = ok(&mut s, r#"{"cmd":"regions"}"#);
    assert!(
        regions
            .get("regions")
            .and_then(Value::as_array)
            .unwrap()
            .len()
            >= 3
    );
}

#[test]
fn code_in_memory_is_disassembled_with_the_instructions_before() {
    let mut s = Session::new();
    ok(&mut s, r#"{"cmd":"new"}"#);
    // push {r4, lr} ; movs r0, #5 ; bl +0 (32 bits) ; bx lr
    ok(
        &mut s,
        r#"{"cmd":"memory_write","address":"0x20020000","hex":"10b50520 00f000f8 7047"}"#
            .replace(' ', "")
            .as_str(),
    );
    let reply = ok(
        &mut s,
        r#"{"cmd":"disasm","address":"0x20020004","count":2,"before":2}"#,
    );
    let lines = reply.get("lines").and_then(Value::as_array).unwrap();
    let text: Vec<String> = lines
        .iter()
        .map(|l| {
            format!(
                "{:x} {} {}",
                l.get("address").and_then(Value::as_i64).unwrap(),
                l.get("mnemonic").and_then(Value::as_str).unwrap(),
                l.get("operands").and_then(Value::as_str).unwrap()
            )
        })
        .collect();
    assert_eq!(
        text,
        [
            "20020000 push {r4, lr}",
            "20020002 movs r0, #5",
            "20020004 bl 0x20020008",
            "20020008 bx lr",
        ]
    );
    assert_eq!(lines[2].get("size").and_then(Value::as_i64), Some(4));
    assert_eq!(
        lines[2].get("target").and_then(Value::as_i64),
        Some(0x2002_0008)
    );
}

fn stop_pc(reply: &Value) -> (String, i64) {
    let stop = reply.get("stop").unwrap();
    (
        stop.get("kind")
            .and_then(Value::as_str)
            .unwrap()
            .to_string(),
        stop.get("pc").and_then(Value::as_i64).unwrap_or(-1),
    )
}

fn pc(s: &mut Session) -> i64 {
    ok(s, r#"{"cmd":"cpu"}"#)
        .get("pc")
        .and_then(Value::as_i64)
        .unwrap()
}

#[test]
fn breakpoints_stop_before_the_instruction_and_steps_move_one_instruction() {
    let nwa = include_bytes!("apps/bin/keys.nwa");
    let mut s = Session::new();
    ok(
        &mut s,
        &format!(r#"{{"cmd":"load","nwa":"{}"}}"#, json::base64_encode(nwa)),
    );
    let entry = pc(&mut s);
    ok(&mut s, &format!(r#"{{"cmd":"break","address":{entry}}}"#));
    let breaks = ok(&mut s, r#"{"cmd":"breaks"}"#);
    assert_eq!(
        breaks
            .get("breakpoints")
            .and_then(Value::as_array)
            .unwrap()
            .len(),
        1
    );
    // We stop even before the first instruction; resuming makes it run (no new stop at the same place).
    let ran = ok(&mut s, r#"{"cmd":"run","instructions":1000}"#);
    assert_eq!(stop_pc(&ran), ("breakpoint".to_string(), entry));
    assert_eq!(pc(&mut s), entry);
    let ran = ok(&mut s, r#"{"cmd":"run","instructions":1000}"#);
    assert_ne!(stop_pc(&ran).0, "breakpoint", "{ran}");
    assert_ne!(pc(&mut s), entry);
    // A step runs exactly one instruction, even on a breakpoint.
    ok(&mut s, r#"{"cmd":"launch"}"#);
    assert_eq!(pc(&mut s), entry);
    let stepped = ok(&mut s, r#"{"cmd":"step"}"#);
    assert_eq!(stepped.get("instructions").and_then(Value::as_i64), Some(1));
    assert_ne!(pc(&mut s), entry);
    // Remove the breakpoint.
    let removed = ok(&mut s, &format!(r#"{{"cmd":"unbreak","address":{entry}}}"#));
    assert_eq!(removed.get("removed"), Some(&Value::Bool(true)));
    // Writable registers.
    ok(
        &mut s,
        r#"{"cmd":"cpu_set","register":"r3","value":"0xdeadbeef"}"#,
    );
    let cpu = ok(&mut s, r#"{"cmd":"cpu"}"#);
    assert_eq!(
        cpu.get("r").and_then(Value::as_array).unwrap()[3].as_i64(),
        Some(0xdead_beef)
    );
    assert!(
        error(&mut s, r#"{"cmd":"cpu_set","register":"r99","value":1}"#)
            .contains("unknown register")
    );
}

fn address_of(s: &mut Session, name: &str) -> i64 {
    let found = ok(s, &format!(r#"{{"cmd":"symbols","query":"{name}"}}"#));
    found.get("symbols").and_then(Value::as_array).unwrap()[0]
        .get("address")
        .and_then(Value::as_i64)
        .unwrap()
}

#[test]
fn functions_have_names_and_the_call_stack_is_rebuilt_from_the_stack() {
    let nwa = include_bytes!("apps/bin/keys.nwa");
    let mut s = Session::new();
    ok(
        &mut s,
        &format!(r#"{{"cmd":"load","nwa":"{}"}}"#, json::base64_encode(nwa)),
    );
    let main = address_of(&mut s, "main");
    let scan = address_of(&mut s, "eadk_keyboard_scan");
    let named = ok(
        &mut s,
        &format!(r#"{{"cmd":"symbol","address":{}}}"#, main + 6),
    );
    assert_eq!(named.get("name").and_then(Value::as_str), Some("main"));
    assert_eq!(named.get("offset").and_then(Value::as_i64), Some(6));
    // We stop in the function called by `main`: the call stack goes back up to `main`.
    ok(&mut s, &format!(r#"{{"cmd":"break","address":{scan}}}"#));
    let ran = ok(&mut s, r#"{"cmd":"run","instructions":1000000}"#);
    assert_eq!(stop_pc(&ran), ("breakpoint".to_string(), scan));
    let trace = ok(&mut s, r#"{"cmd":"backtrace"}"#);
    let frames = trace.get("frames").and_then(Value::as_array).unwrap();
    assert_eq!(
        frames[0].get("symbol").and_then(Value::as_str),
        Some("eadk_keyboard_scan")
    );
    assert!(
        frames[1..].iter().any(|f| f
            .get("symbol")
            .and_then(Value::as_str)
            .is_some_and(|n| n.starts_with("main"))),
        "{trace}"
    );
    // The disassembly names the targets and labels the start of functions.
    let code = ok(
        &mut s,
        &format!(r#"{{"cmd":"disasm","address":{main},"count":40}}"#),
    );
    let rows = code.get("lines").and_then(Value::as_array).unwrap();
    assert_eq!(rows[0].get("label").and_then(Value::as_str), Some("main"));
    assert!(
        rows.iter()
            .any(|r| r.get("target_symbol").and_then(Value::as_str) == Some("eadk_keyboard_scan")),
        "{code}"
    );
}

#[test]
fn the_profile_counts_where_the_time_goes() {
    let nwa = include_bytes!("apps/bin/integer.nwa");
    let mut s = Session::new();
    ok(
        &mut s,
        &format!(r#"{{"cmd":"load","nwa":"{}"}}"#, json::base64_encode(nwa)),
    );
    assert!(error(&mut s, r#"{"cmd":"profile","action":"nope"}"#).contains("unknown action"));
    // An infinite loop in RAM (`b .`): all the samples fall on it.
    ok(
        &mut s,
        r#"{"cmd":"memory_write","address":"0x20020000","hex":"fee7"}"#,
    );
    ok(
        &mut s,
        r#"{"cmd":"cpu_set","register":"pc","value":"0x20020000"}"#,
    );
    ok(&mut s, r#"{"cmd":"profile","action":"start"}"#);
    ok(&mut s, r#"{"cmd":"run","instructions":100000}"#);
    let report = ok(&mut s, r#"{"cmd":"profile","action":"stop"}"#);
    let total = report.get("total").and_then(Value::as_i64).unwrap();
    assert!(total >= 100_000 / 600, "{total} samples");
    let addresses = report.get("addresses").and_then(Value::as_array).unwrap();
    assert_eq!(addresses.len(), 1, "{report}");
    assert_eq!(
        addresses[0].get("address").and_then(Value::as_i64),
        Some(0x2002_0000)
    );
    let functions = report.get("functions").and_then(Value::as_array).unwrap();
    assert_eq!(functions.len(), 1, "{report}");
    // Stopped: nothing is sampled any more.
    let after = ok(&mut s, r#"{"cmd":"profile","action":"get"}"#);
    assert_eq!(after.get("running"), Some(&Value::Bool(false)));
    assert_eq!(after.get("total").and_then(Value::as_i64), Some(0));
}

#[test]
fn system_calls_are_logged_with_their_arguments_on_demand() {
    let nwa = include_bytes!("apps/bin/keys.nwa");
    let mut s = Session::new();
    ok(
        &mut s,
        &format!(r#"{{"cmd":"load","nwa":"{}"}}"#, json::base64_encode(nwa)),
    );
    assert_eq!(
        ok(&mut s, r#"{"cmd":"svc_log"}"#).get("running"),
        Some(&Value::Bool(false))
    );
    ok(&mut s, r#"{"cmd":"svc_log","action":"start"}"#);
    ok(&mut s, r#"{"cmd":"run","frames":3}"#);
    let log = ok(&mut s, r#"{"cmd":"svc_log"}"#);
    let calls = log.get("calls").and_then(Value::as_array).unwrap();
    assert!(calls.len() >= 3, "{log}");
    // The application waits for the vertical sync (21) and reads the keyboard (34).
    let numbers: Vec<i64> = calls
        .iter()
        .map(|c| c.get("svc").and_then(Value::as_i64).unwrap())
        .collect();
    assert!(
        numbers.contains(&21) && numbers.contains(&34),
        "{numbers:?}"
    );
    assert!(
        calls[0]
            .get("args")
            .and_then(Value::as_array)
            .unwrap()
            .len()
            == 4
    );
    // `since` only returns the more recent calls.
    let total = log.get("total").and_then(Value::as_i64).unwrap();
    let later = ok(&mut s, &format!(r#"{{"cmd":"svc_log","since":{total}}}"#));
    assert!(
        later
            .get("calls")
            .and_then(Value::as_array)
            .unwrap()
            .is_empty()
    );
    ok(&mut s, r#"{"cmd":"svc_log","action":"stop"}"#);
    assert!(error(&mut s, r#"{"cmd":"svc_log","action":"nope"}"#).contains("unknown action"));
}

fn word(s: &mut Session, address: u32) -> u32 {
    let reply = ok(
        s,
        &format!(r#"{{"cmd":"memory_read","address":{address},"length":4}}"#),
    );
    let hex = reply.get("hex").and_then(Value::as_str).unwrap();
    let bytes = json::hex_decode(hex).unwrap();
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

#[test]
fn a_fault_fills_the_fault_registers_like_the_processor_would() {
    let nwa = include_bytes!("apps/bin/keys.nwa");
    let mut s = Session::new();
    ok(
        &mut s,
        &format!(r#"{{"cmd":"load","nwa":"{}"}}"#, json::base64_encode(nwa)),
    );
    // At the start: the identifier of a Cortex-M7 and no fault.
    assert_eq!(word(&mut s, 0xe000_ed00), 0x411f_c270);
    assert_eq!(word(&mut s, 0xe000_ed28), 0);
    // ldr r1, [r0] with r0 = 0x10 (outside any memory), run from RAM.
    ok(
        &mut s,
        r#"{"cmd":"memory_write","address":"0x20020000","hex":"0168"}"#,
    );
    ok(
        &mut s,
        r#"{"cmd":"cpu_set","register":"pc","value":"0x20020000"}"#,
    );
    ok(&mut s, r#"{"cmd":"cpu_set","register":"r0","value":16}"#);
    let ran = ok(&mut s, r#"{"cmd":"run","instructions":10}"#);
    assert_eq!(stop_pc(&ran), ("fault".to_string(), 0x2002_0000), "{ran}");
    // Precise BusFault (PRECISERR, BFARVALID), escalated to HardFault (FORCED), address in BFAR.
    assert_eq!(word(&mut s, 0xe000_ed28), (1 << 9) | (1 << 15));
    assert_eq!(word(&mut s, 0xe000_ed38), 0x10);
    assert_eq!(word(&mut s, 0xe000_ed2c), 1 << 30);
    assert_eq!(word(&mut s, 0xe000_ed04) & 0x1ff, 3);
    // The application cannot write them (read-only), and restarting clears them.
    ok(&mut s, r#"{"cmd":"launch"}"#);
    assert_eq!(word(&mut s, 0xe000_ed28), 0);
    // Going to run code where there is nothing: bus error on the instruction fetch (IBUSERR).
    ok(
        &mut s,
        r#"{"cmd":"cpu_set","register":"pc","value":"0x1000"}"#,
    );
    let ran = ok(&mut s, r#"{"cmd":"run","instructions":10}"#);
    assert_eq!(stop_pc(&ran), ("fault".to_string(), 0x1000), "{ran}");
    assert_eq!(word(&mut s, 0xe000_ed28), 1 << 8);
    ok(&mut s, r#"{"cmd":"launch"}"#);
    assert_eq!(word(&mut s, 0xe000_ed28), 0);
    assert_eq!(word(&mut s, 0xe000_ed00), 0x411f_c270);
}

#[test]
fn a_conditional_breakpoint_only_stops_when_its_condition_holds() {
    let nwa = include_bytes!("apps/bin/keys.nwa");
    let mut s = Session::new();
    ok(
        &mut s,
        &format!(r#"{{"cmd":"load","nwa":"{}"}}"#, json::base64_encode(nwa)),
    );
    // movs r0, #0 ; adds r0, #1 ; b (back to the `adds`): r0 counts the rounds.
    ok(
        &mut s,
        r#"{"cmd":"memory_write","address":"0x20020000","hex":"002001 30fde7"}"#
            .replace(' ', "")
            .as_str(),
    );
    ok(
        &mut s,
        r#"{"cmd":"cpu_set","register":"pc","value":"0x20020000"}"#,
    );
    ok(
        &mut s,
        r#"{"cmd":"break","address":"0x20020004","condition":{"register":"r0","op":"==","value":3}}"#,
    );
    let ran = ok(&mut s, r#"{"cmd":"run","instructions":1000}"#);
    assert_eq!(
        stop_pc(&ran),
        ("breakpoint".to_string(), 0x2002_0004),
        "{ran}"
    );
    let cpu = ok(&mut s, r#"{"cmd":"cpu"}"#);
    assert_eq!(
        cpu.get("r").and_then(Value::as_array).unwrap()[0].as_i64(),
        Some(3)
    );
    let breaks = ok(&mut s, r#"{"cmd":"breaks"}"#);
    let details = breaks.get("details").and_then(Value::as_array).unwrap();
    let condition = details[0].get("condition").unwrap();
    assert_eq!(
        condition.get("register").and_then(Value::as_str),
        Some("r0")
    );
    assert_eq!(condition.get("op").and_then(Value::as_str), Some("=="));
    assert!(
        error(
            &mut s,
            r#"{"cmd":"break","address":1,"condition":{"register":"r0","op":"~","value":1}}"#
        )
        .contains("unknown comparison")
    );
    assert!(
        error(
            &mut s,
            r#"{"cmd":"break","address":1,"condition":{"register":"rr","op":"==","value":1}}"#
        )
        .contains("unknown register")
    );
}

/// (r0 to r12, sp, lr, pc, xpsr) and the screen fingerprint: everything that going back in time must restore.
fn snapshot(s: &mut Session) -> (Vec<i64>, i64, String) {
    let cpu = ok(s, r#"{"cmd":"cpu"}"#);
    let mut regs: Vec<i64> = cpu
        .get("r")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|v| v.as_i64().unwrap())
        .collect();
    for name in ["sp", "lr", "pc", "xpsr"] {
        regs.push(cpu.get(name).and_then(Value::as_i64).unwrap());
    }
    let cycles = cpu.get("instructions").and_then(Value::as_i64).unwrap();
    let screen = ok(s, r#"{"cmd":"screen"}"#);
    (
        regs,
        cycles,
        screen
            .get("crc32")
            .and_then(Value::as_str)
            .unwrap()
            .to_owned(),
    )
}

#[test]
fn history_goes_back_in_time_and_replays_keys_and_time_exactly() {
    let nwa = include_bytes!("apps/bin/keys.nwa");
    let mut s = Session::new();
    ok(
        &mut s,
        &format!(r#"{{"cmd":"load","nwa":"{}"}}"#, json::base64_encode(nwa)),
    );
    assert_eq!(
        ok(&mut s, r#"{"cmd":"history"}"#).get("recording"),
        Some(&Value::Bool(false))
    );
    assert!(error(&mut s, r#"{"cmd":"step_back"}"#).contains("history"));
    ok(
        &mut s,
        r#"{"cmd":"history","action":"start","interval":1000,"capacity":50}"#,
    );
    // A walk instruction by instruction, with a key and time passing: the state of each moment is noted.
    let mut seen = vec![snapshot(&mut s)];
    for i in 0..4000 {
        if i == 1200 {
            ok(&mut s, r#"{"cmd":"key","key":"ok","action":"press"}"#);
        }
        if i == 2500 {
            ok(&mut s, r#"{"cmd":"advance","ms":20}"#);
            ok(&mut s, r#"{"cmd":"key","key":"ok","action":"release"}"#);
        }
        ok(&mut s, r#"{"cmd":"step"}"#);
        seen.push(snapshot(&mut s));
    }
    let status = ok(&mut s, r#"{"cmd":"history"}"#);
    assert!(
        status.get("checkpoints").and_then(Value::as_i64).unwrap() >= 4,
        "{status}"
    );
    // Going back to various moments (within the same restore interval or several earlier) restores exactly the noted state.
    for target in [3999usize, 3000, 2501, 2499, 1201, 1000, 7, 1] {
        ok(
            &mut s,
            &format!(r#"{{"cmd":"history_goto","cycles":{target}}}"#),
        );
        let (regs, cycles, screen) = snapshot(&mut s);
        let (want_regs, want_cycles, want_screen) = &seen[target];
        assert_eq!(cycles, *want_cycles, "moments at {target}");
        assert_eq!(&regs, want_regs, "registers at {target}");
        assert_eq!(&screen, want_screen, "screen at {target}");
    }
    // One step back, then one step forward: the state is that of before.
    ok(&mut s, r#"{"cmd":"history_goto","cycles":3000}"#);
    ok(&mut s, r#"{"cmd":"step_back"}"#);
    assert_eq!(snapshot(&mut s).0, seen[2999].0);
    ok(&mut s, r#"{"cmd":"step"}"#);
    assert_eq!(snapshot(&mut s).0, seen[3000].0);
    // Changing memory starts over from a new history: we no longer go back before this moment.
    ok(
        &mut s,
        r#"{"cmd":"memory_write","address":"0x20020000","hex":"00"}"#,
    );
    let status = ok(&mut s, r#"{"cmd":"history"}"#);
    assert_eq!(status.get("checkpoints").and_then(Value::as_i64), Some(1));
    assert!(error(&mut s, r#"{"cmd":"history_goto","cycles":10}"#).contains("no history"));
    ok(&mut s, r#"{"cmd":"history","action":"stop"}"#);
    assert_eq!(
        ok(&mut s, r#"{"cmd":"history"}"#).get("recording"),
        Some(&Value::Bool(false))
    );
}

#[test]
fn reverse_continue_stops_at_the_previous_breakpoint() {
    let nwa = include_bytes!("apps/bin/keys.nwa");
    let mut s = Session::new();
    ok(
        &mut s,
        &format!(r#"{{"cmd":"load","nwa":"{}"}}"#, json::base64_encode(nwa)),
    );
    ok(
        &mut s,
        r#"{"cmd":"history","action":"start","interval":1000,"capacity":50}"#,
    );
    let mut pcs = vec![snapshot(&mut s).0[15]];
    for _ in 0..3000 {
        ok(&mut s, r#"{"cmd":"step"}"#);
        pcs.push(snapshot(&mut s).0[15]);
    }
    // A breakpoint on an instruction passed several times: we wait for the last one before the end.
    let target_pc = pcs[2000];
    let last_before_end = pcs
        .iter()
        .rposition(|&p| p == target_pc && p != pcs[3000])
        .unwrap_or(0);
    let last = (0..3000).rev().find(|&i| pcs[i] == target_pc).unwrap();
    assert!(last_before_end <= last);
    ok(
        &mut s,
        &format!(r#"{{"cmd":"break","address":{target_pc}}}"#),
    );
    let back = ok(&mut s, r#"{"cmd":"reverse_continue"}"#);
    let stop = back.get("stop").unwrap();
    assert_eq!(
        stop.get("kind").and_then(Value::as_str),
        Some("breakpoint"),
        "{back}"
    );
    assert_eq!(
        back.get("cycles").and_then(Value::as_i64),
        Some(last as i64),
        "{back}"
    );
    assert_eq!(snapshot(&mut s).0[15], target_pc);
    // Going back further: the previous occurrence, or the start of the history.
    let again = ok(&mut s, r#"{"cmd":"reverse_continue"}"#);
    let earlier = (0..last).rev().find(|&i| pcs[i] == target_pc);
    match earlier {
        Some(i) => assert_eq!(
            again.get("cycles").and_then(Value::as_i64),
            Some(i as i64),
            "{again}"
        ),
        None => assert_eq!(
            again
                .get("stop")
                .and_then(|s| s.get("kind"))
                .and_then(Value::as_str),
            Some("history_start"),
            "{again}"
        ),
    }
}

#[test]
fn watchpoints_are_listed_and_removed() {
    let mut s = Session::new();
    ok(&mut s, r#"{"cmd":"new"}"#);
    let id = ok(
        &mut s,
        r#"{"cmd":"watch","address":"0x20020000","length":4,"kind":"readwrite","stop":true}"#,
    )
    .get("id")
    .and_then(Value::as_i64)
    .unwrap();
    let list = ok(&mut s, r#"{"cmd":"watch_list"}"#);
    let watches = list.get("watches").and_then(Value::as_array).unwrap();
    assert_eq!(watches.len(), 1);
    assert_eq!(watches[0].get("id").and_then(Value::as_i64), Some(id));
    assert_eq!(
        watches[0].get("address").and_then(Value::as_i64),
        Some(0x2002_0000)
    );
    assert_eq!(watches[0].get("length").and_then(Value::as_i64), Some(4));
    assert_eq!(
        watches[0].get("kind").and_then(Value::as_str),
        Some("readwrite")
    );
    assert_eq!(watches[0].get("stop"), Some(&Value::Bool(true)));
    ok(&mut s, &format!(r#"{{"cmd":"unwatch","id":{id}}}"#));
    let list = ok(&mut s, r#"{"cmd":"watch_list"}"#);
    assert!(
        list.get("watches")
            .and_then(Value::as_array)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn running_without_an_app_is_an_error() {
    let mut s = Session::new();
    ok(&mut s, r#"{"cmd":"new"}"#);
    assert!(error(&mut s, r#"{"cmd":"run"}"#).contains("no application"));
}

#[test]
fn the_session_draws_the_same_screen_as_the_corpus_reference() {
    let Some(apps) = support::corpus() else {
        return support::skip_without_corpus();
    };
    let (_, nwa) = apps
        .iter()
        .find(|(n, _)| n.starts_with("sierpinski"))
        .unwrap();
    let mut s = Session::new();
    let load = format!(
        r#"{{"cmd":"load","model":"n0110","nwa":"{}"}}"#,
        json::base64_encode(nwa)
    );
    let loaded = ok(&mut s, &load);
    assert!(loaded.get("app").and_then(|a| a.get("name")).is_some());

    let ran = ok(&mut s, r#"{"cmd":"run","instructions":40000000}"#);
    assert_eq!(
        ran.get("stop")
            .and_then(|s| s.get("kind"))
            .and_then(Value::as_str),
        Some("budget")
    );
    let screen = ok(&mut s, r#"{"cmd":"screen","rgba":true}"#);
    // Same fingerprint as in tests/golden/screens.tsv (launched by `emulator_corpus`).
    assert_eq!(
        screen.get("crc32").and_then(Value::as_str),
        Some("a6a4533d")
    );
    let rgba = json::base64_decode(screen.get("rgba").and_then(Value::as_str).unwrap()).unwrap();
    assert_eq!(rgba.len(), 320 * 240 * 4);
    // The PNG is the host's business: the core refuses it.
    assert!(error(&mut s, r#"{"cmd":"screen","png":true}"#).contains("host side"));

    let usage = ok(&mut s, r#"{"cmd":"usage"}"#);
    assert!(
        usage
            .get("stack_low_water")
            .and_then(Value::as_i64)
            .is_some()
    );
    let cpu = ok(&mut s, r#"{"cmd":"cpu"}"#);
    assert_eq!(cpu.get("r").and_then(Value::as_array).unwrap().len(), 13);
    let svcs = ok(&mut s, r#"{"cmd":"svc_stats"}"#);
    assert!(
        !svcs
            .get("counts")
            .and_then(Value::as_array)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn keys_reach_the_app_and_waiting_is_reported() {
    let Some(apps) = support::corpus() else {
        return support::skip_without_corpus();
    };
    let (_, nwa) = apps
        .iter()
        .find(|(n, _)| n.starts_with("mandelbrot"))
        .unwrap();
    let mut s = Session::new();
    ok(
        &mut s,
        &format!(r#"{{"cmd":"load","nwa":"{}"}}"#, json::base64_encode(nwa)),
    );
    let ran = ok(&mut s, r#"{"cmd":"run","instructions":100000000}"#);
    let kind = ran
        .get("stop")
        .and_then(|s| s.get("kind"))
        .and_then(Value::as_str);
    assert_eq!(kind, Some("wait_event"), "{ran}");
    assert!(error(&mut s, r#"{"cmd":"key","key":"nope"}"#).contains("unknown key"));
    ok(&mut s, r#"{"cmd":"key","key":"ok","action":"press"}"#);
    let ran = ok(&mut s, r#"{"cmd":"run","instructions":1000000}"#);
    assert_ne!(
        ran.get("stop")
            .and_then(|s| s.get("kind"))
            .and_then(Value::as_str),
        Some("fault"),
        "{ran}"
    );
}

/// Plays the start of a minesweeper game and returns the screen (RGB565, decoded base64).
fn play_minesweeper(firmware: &str) -> Option<Vec<u8>> {
    let apps = support::corpus()?;
    let (_, nwa) = apps
        .iter()
        .find(|(n, _)| n.starts_with("minesweeper-1.3.5"))?;
    let mut s = Session::new();
    ok(
        &mut s,
        &format!(
            r#"{{"cmd":"load","model":"n0110","firmware":"{firmware}","nwa":"{}"}}"#,
            json::base64_encode(nwa)
        ),
    );
    ok(&mut s, r#"{"cmd":"run","instructions":20000000}"#);
    for key in ["ok", "ok", "down", "ok", "ok"] {
        ok(
            &mut s,
            &format!(r#"{{"cmd":"key","key":"{key}","action":"press"}}"#),
        );
        ok(&mut s, r#"{"cmd":"run","instructions":3000000}"#);
        ok(
            &mut s,
            &format!(r#"{{"cmd":"key","key":"{key}","action":"release"}}"#),
        );
        ok(&mut s, r#"{"cmd":"run","instructions":3000000}"#);
    }
    let screen = ok(&mut s, r#"{"cmd":"screen","rgb565":true}"#);
    json::base64_decode(screen.get("rgb565").and_then(Value::as_str).unwrap())
}

fn pixel(screen: &[u8], x: usize, y: usize) -> u16 {
    let i = (y * 320 + x) * 2;
    u16::from_le_bytes([screen[i], screen[i + 1]])
}

#[test]
fn eadkp_apps_find_their_storage_with_the_default_firmware() {
    // Minesweeper (written with eadkp) guesses the model from the flash: with the layout of the
    // recorded devices it finds the file system; the game is played.
    let Some(screen) = play_minesweeper("24") else {
        return support::skip_without_corpus();
    };
    assert_ne!(
        pixel(&screen, 160, 200),
        0xf800,
        "the screen is not that of a panic"
    );
}

#[test]
fn the_26_4_0_layout_fools_the_model_detection_of_eadkp_apps() {
    // Reproduces the known behaviour (see the profile documentation): with the
    // userland header at 0x90020000 on N0110, the application thinks it is on N0120 and its file
    // system looks invalid to it. It displays the red screen of its panic.
    let Some(screen) = play_minesweeper("26.4.0") else {
        return support::skip_without_corpus();
    };
    assert_eq!(pixel(&screen, 160, 200), 0xf800);
}

#[test]
fn an_unknown_firmware_is_refused() {
    let mut s = Session::new();
    assert!(error(&mut s, r#"{"cmd":"new","firmware":"1.0"}"#).contains("unknown firmware"));
}

fn time_ms(reply: &Value) -> i64 {
    reply.get("time_ms").and_then(Value::as_i64).unwrap()
}

fn stop_kind(reply: &Value) -> &str {
    reply
        .get("stop")
        .and_then(|s| s.get("kind"))
        .and_then(Value::as_str)
        .unwrap()
}

#[test]
fn with_the_host_clock_time_only_moves_when_the_host_says_so() {
    let Some(apps) = support::corpus() else {
        return support::skip_without_corpus();
    };
    // compressor waits 10 ms (msleep) between two keyboard reads.
    let (_, nwa) = apps
        .iter()
        .find(|(n, _)| n.starts_with("compressor-1.0.0"))
        .unwrap();
    let mut s = Session::new();
    ok(
        &mut s,
        &format!(
            r#"{{"cmd":"load","clock":"host","nwa":"{}"}}"#,
            json::base64_encode(nwa)
        ),
    );
    let first = ok(&mut s, r#"{"cmd":"run","instructions":10000000}"#);
    assert_eq!(stop_kind(&first), "sleep", "{first}");
    assert_eq!(time_ms(&first), 0);

    // "Pause": the host restarts execution without letting time pass, even for a very long time. Nothing
    // happens for the application, which stays asleep without its clock moving.
    for _ in 0..20 {
        let again = ok(&mut s, r#"{"cmd":"run","instructions":50000000}"#);
        assert_eq!(stop_kind(&again), "sleep");
        assert_eq!(time_ms(&again), 0);
    }

    // The host's time advances: the application wakes up, then goes back to sleep.
    ok(&mut s, r#"{"cmd":"advance","ms":10}"#);
    let woken = ok(&mut s, r#"{"cmd":"run","instructions":10000000}"#);
    assert_eq!(stop_kind(&woken), "sleep");
    assert_eq!(time_ms(&woken), 10);
    // Microseconds are accepted.
    ok(&mut s, r#"{"cmd":"advance","us":2500}"#);
    assert_eq!(
        time_ms(&ok(&mut s, r#"{"cmd":"run","instructions":1000}"#)),
        12
    );
}

#[test]
fn with_the_virtual_clock_sleeping_jumps_the_time() {
    let Some(apps) = support::corpus() else {
        return support::skip_without_corpus();
    };
    let (_, nwa) = apps
        .iter()
        .find(|(n, _)| n.starts_with("compressor-1.0.0"))
        .unwrap();
    let mut s = Session::new();
    ok(
        &mut s,
        &format!(r#"{{"cmd":"load","nwa":"{}"}}"#, json::base64_encode(nwa)),
    );
    let ran = ok(&mut s, r#"{"cmd":"run","instructions":20000000}"#);
    assert!(
        time_ms(&ran) >= 100,
        "virtual time advances on its own: {ran}"
    );
}

#[test]
fn an_unknown_clock_is_refused() {
    let mut s = Session::new();
    assert!(error(&mut s, r#"{"cmd":"new","clock":"moon"}"#).contains("unknown clock"));
}

#[test]
fn the_simulation_time_is_readable_at_any_moment_and_stops_without_the_host() {
    let Some(apps) = support::corpus() else {
        return support::skip_without_corpus();
    };
    let (_, nwa) = apps
        .iter()
        .find(|(n, _)| n.starts_with("compressor-1.0.0"))
        .unwrap();
    let mut s = Session::new();
    ok(
        &mut s,
        &format!(
            r#"{{"cmd":"load","clock":"host","nwa":"{}"}}"#,
            json::base64_encode(nwa)
        ),
    );
    let time = |s: &mut Session| {
        let r = ok(s, r#"{"cmd":"time"}"#);
        (
            r.get("time_us").and_then(Value::as_i64).unwrap(),
            r.get("time_ms").and_then(Value::as_i64).unwrap(),
        )
    };
    assert_eq!(time(&mut s), (0, 0));
    // The application runs, sleeps...: without time given by the host, the simulation time does not move.
    ok(&mut s, r#"{"cmd":"run","instructions":10000000}"#);
    assert_eq!(time(&mut s), (0, 0));
    // Time goes by when the host lets it pass, even if the application sleeps all that time.
    ok(&mut s, r#"{"cmd":"advance","us":1500}"#);
    assert_eq!(time(&mut s), (1500, 1));
    ok(&mut s, r#"{"cmd":"advance","ms":20}"#);
    assert_eq!(time(&mut s), (21_500, 21));
    // It is indeed the time the application sees: the reply of `run` gives the same value.
    let ran = ok(&mut s, r#"{"cmd":"run","instructions":1000}"#);
    assert_eq!(ran.get("time_ms").and_then(Value::as_i64), Some(21));
}

#[test]
fn the_cpu_speed_is_chosen_per_device_and_can_change_later() {
    let mut s = Session::new();
    // By default: the model frequency; the custom frequency is that of the N0110.
    let r = ok(&mut s, r#"{"cmd":"new","model":"n0120"}"#);
    assert_eq!(r.get("speed").and_then(Value::as_str), Some("model"));
    assert_eq!(r.get("mhz").and_then(Value::as_u64), Some(192));
    assert_eq!(r.get("cpu_mhz").and_then(Value::as_u64), Some(540));
    assert_eq!(r.get("limit_mhz").and_then(Value::as_u64), Some(540));

    // A frequency given without changing mode is stored but ignored.
    let r = ok(&mut s, r#"{"cmd":"speed","mhz":50}"#);
    assert_eq!(r.get("speed").and_then(Value::as_str), Some("model"));
    assert_eq!(r.get("mhz").and_then(Value::as_u64), Some(50));
    assert_eq!(r.get("cpu_mhz").and_then(Value::as_u64), Some(540));

    let r = ok(&mut s, r#"{"cmd":"speed","speed":"custom"}"#);
    assert_eq!(r.get("cpu_mhz").and_then(Value::as_u64), Some(50));
    assert_eq!(r.get("limit_mhz").and_then(Value::as_u64), Some(50));

    // Without a limit: nothing to apply, the virtual time keeps the model frequency.
    let r = ok(&mut s, r#"{"cmd":"speed","speed":"max"}"#);
    assert_eq!(r.get("limit_mhz"), Some(&Value::Null));
    assert_eq!(r.get("cpu_mhz").and_then(Value::as_u64), Some(540));

    // With no field, the command returns the state; a new creation request can set everything.
    let r = ok(&mut s, r#"{"cmd":"speed"}"#);
    assert_eq!(r.get("speed").and_then(Value::as_str), Some("max"));
    let r = ok(
        &mut s,
        r#"{"cmd":"new","model":"n0110","speed":"custom","mhz":100}"#,
    );
    assert_eq!(r.get("cpu_mhz").and_then(Value::as_u64), Some(100));
}

#[test]
fn bad_speeds_are_errors() {
    let mut s = Session::new();
    ok(&mut s, r#"{"cmd":"new"}"#);
    assert!(error(&mut s, r#"{"cmd":"speed","speed":"turbo"}"#).contains("unknown speed"));
    assert!(error(&mut s, r#"{"cmd":"speed","mhz":0}"#).contains("mhz"));
    assert!(error(&mut s, r#"{"cmd":"speed","mhz":"fast"}"#).contains("mhz"));
    assert!(error(&mut s, r#"{"cmd":"speed","mhz":1000000}"#).contains("between 1 and"));
    // The command needs a device.
    let mut empty = Session::new();
    assert!(!error(&mut empty, r#"{"cmd":"speed"}"#).is_empty());
}
