//! Source code debugging: lines, stack, variables and expressions, line stepping, read from the DWARF information
//! of `tests/apps/bin/debugme.nwa` (compiled with `-O0 -g`, see `tests/apps/src/debugme.c`).

use nwasabi::json::{self, Value, ValueExt};
use nwasabi::session::Session;

fn app(name: &str) -> String {
    let path = format!("{}/tests/apps/bin/{name}.nwa", env!("CARGO_MANIFEST_DIR"));
    json::base64_encode(&std::fs::read(path).unwrap())
}

fn cmd(name: &str) -> Value {
    Value::object().with("cmd", name)
}

fn call(session: &mut Session, request: Value) -> Value {
    let reply = session.handle(&request);
    assert_eq!(reply["ok"], true, "{request} -> {reply}");
    reply
}

fn debugme() -> Session {
    let mut session = Session::new();
    call(&mut session, cmd("load").with("nwa", app("debugme")));
    session
}

/// Sets a breakpoint at `function`, runs up to it and returns the reply of `run`.
fn run_to_function(session: &mut Session, name: &str) -> Value {
    call(session, cmd("break_function").with("name", name));
    call(session, cmd("run").with("instructions", 5_000_000u64))
}

fn eval(session: &mut Session, expr: &str) -> Value {
    call(session, cmd("eval").with("expr", expr))
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_owned()
}

#[test]
fn an_application_with_debug_info_lists_its_sources_and_functions() {
    let mut s = debugme();
    let info = call(&mut s, cmd("debug_info"));
    assert_eq!(info["available"], true);
    assert_eq!(info["files"][0]["path"], "src/debugme.c");
    assert_eq!(info["functions"], 6);
    assert!(info["globals"].as_u64().unwrap() >= 2);
}

#[test]
fn an_application_without_debug_info_says_so() {
    let mut s = Session::new();
    call(&mut s, cmd("load").with("nwa", app("integer")));
    assert_eq!(call(&mut s, cmd("debug_info"))["available"], false);
    let reply = s.handle(&cmd("frames"));
    assert_eq!(reply["ok"], false);
    assert!(text(&reply, "error").contains("-g"), "{reply}");
}

#[test]
fn addresses_map_to_lines_and_back() {
    let mut s = debugme();
    let at = call(&mut s, cmd("break_function").with("name", "add"));
    assert_eq!(at["function"], "add");
    assert_eq!(
        at["line"], 15,
        "after the prologue: the first line of the body"
    );
    let found = call(
        &mut s,
        cmd("line_at").with("address", at["address"].clone()),
    );
    assert_eq!(found["line"], 15);

    // A line without code (the comment, line 1) lands on the first line that has some.
    let b = call(
        &mut s,
        cmd("break_line")
            .with("file", "debugme.c")
            .with("line", 12u64),
    );
    assert_eq!(
        b["line"], 14,
        "the declaration of `add` is the first line with code"
    );
    let lines = call(&mut s, cmd("source_lines").with("file", "src/debugme.c"));
    let list: Vec<u64> = lines["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_u64().unwrap())
        .collect();
    assert!(
        list.contains(&15) && list.contains(&44) && !list.contains(&13),
        "{list:?}"
    );
}

#[test]
fn a_breakpoint_shows_the_stack_the_parameters_and_the_locals() {
    let mut s = debugme();
    let stop = run_to_function(&mut s, "factorial");
    assert_eq!(stop["stop"]["kind"], "breakpoint");
    let frames = call(&mut s, cmd("frames"));
    let names: Vec<String> = frames["frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| text(f, "function"))
        .collect();
    assert_eq!(&names[..2], ["factorial", "main"], "{frames}");
    assert_eq!(
        frames["frames"][1]["line"], 40,
        "the line of the call in main"
    );

    let locals = call(&mut s, cmd("locals"));
    assert_eq!(locals["params"][0]["name"], "n");
    assert_eq!(locals["params"][0]["value"], "5");
    assert_eq!(locals["locals"][0]["name"], "rest");
}

#[test]
fn the_stack_of_a_recursion_is_exact() {
    let mut s = debugme();
    call(&mut s, cmd("break_function").with("name", "factorial"));
    // Four more stops: n is 5, 4, 3, 2 then 1; the most recent frame always shows the current n.
    for n in (1..=5).rev() {
        let stop = call(&mut s, cmd("run").with("instructions", 5_000_000u64));
        assert_eq!(stop["stop"]["kind"], "breakpoint");
        assert_eq!(eval(&mut s, "n")["value"], n.to_string());
        let frames = call(&mut s, cmd("frames"));
        let functions: Vec<String> = frames["frames"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| text(f, "function"))
            .collect();
        let depth = 5 - n + 1;
        assert!(
            functions[..depth].iter().all(|f| f == "factorial"),
            "{functions:?}"
        );
        assert_eq!(functions[depth], "main", "{functions:?}");
    }
    // The variables of a caller frame are read with `frame`: the n of the previous call.
    let up = call(&mut s, cmd("eval").with("expr", "n").with("frame", 1u64));
    assert_eq!(up["value"], "2");
}

#[test]
fn expressions_read_structures_arrays_pointers_and_enumerations() {
    let mut s = debugme();
    run_to_function(&mut s, "fill");
    // `fill(&shape, 10)`: the parameter points to main's structure.
    assert_eq!(eval(&mut s, "base")["value"], "10");
    assert_eq!(eval(&mut s, "shape->corner.y")["value"], "2");
    assert_eq!(eval(&mut s, "shape->color")["value"], "GREEN");
    let name = eval(&mut s, "shape->name");
    assert!(text(&name, "value").ends_with("\"box\""), "{name}");
    assert_eq!(eval(&mut s, "shape->corner.x + base * 2")["value"], "21");
    let whole = eval(&mut s, "*shape");
    assert_eq!(whole["type"], "Shape");
    assert_eq!(whole["children"].as_array().unwrap().len(), 4);
    assert_eq!(eval(&mut s, "origin")["value"], "{x = 3, y = -4}");
    assert_eq!(eval(&mut s, "global_counter")["value"], "7");
    assert_eq!(eval(&mut s, "&origin")["type"], "Point *");

    // An array fills up as the function runs: we look at its elements after the loop.
    call(
        &mut s,
        cmd("break_line")
            .with("file", "debugme.c")
            .with("line", 33u64),
    );
    call(&mut s, cmd("run").with("instructions", 5_000_000u64));
    let flags = eval(&mut s, "shape->flags");
    assert_eq!(flags["value"], "{10, 11, 12}");
    assert_eq!(flags["count"], 3);
    assert_eq!(eval(&mut s, "shape->flags[2]")["value"], "12");
    assert_eq!(eval(&mut s, "total")["value"], "33");
}

#[test]
fn bad_expressions_are_explained() {
    let mut s = debugme();
    run_to_function(&mut s, "fill");
    for (expr, expected) in [
        ("nonexistent", "unknown symbol"),
        ("shape->nothing", "no field"),
        ("base.x", "not a structure"),
        ("1 +", "incomplete"),
        ("base / 0", "division by zero"),
        ("$nothing", "unknown register"),
    ] {
        let reply = s.handle(&cmd("eval").with("expr", expr));
        assert_eq!(reply["ok"], false, "{expr}");
        assert!(
            text(&reply, "error").contains(expected),
            "{expr} -> {reply}"
        );
    }
}

#[test]
fn assigning_changes_the_variable() {
    let mut s = debugme();
    run_to_function(&mut s, "fill");
    call(
        &mut s,
        cmd("assign").with("expr", "base").with("value", 20u64),
    );
    call(
        &mut s,
        cmd("break_line")
            .with("file", "debugme.c")
            .with("line", 33u64),
    );
    call(&mut s, cmd("run").with("instructions", 5_000_000u64));
    // fill writes base, base+1, base+2: 20 + 21 + 22.
    assert_eq!(eval(&mut s, "total")["value"], "63");
    call(
        &mut s,
        cmd("assign")
            .with("expr", "global_counter")
            .with("value", -5i64),
    );
    assert_eq!(eval(&mut s, "global_counter")["value"], "-5");
}

#[test]
fn ptype_describes_types() {
    let mut s = debugme();
    run_to_function(&mut s, "fill");
    let shape = call(&mut s, cmd("ptype").with("expr", "Shape"));
    let t = text(&shape, "type");
    assert!(
        t.contains("Point corner") && t.contains("uint8_t [3] flags") && t.contains("16 bytes"),
        "{t}"
    );
    let color = call(&mut s, cmd("ptype").with("expr", "Color"));
    assert!(text(&color, "type").contains("GREEN = 5"), "{color}");
    let of_value = call(&mut s, cmd("ptype").with("expr", "*shape"));
    assert!(text(&of_value, "type").contains("struct"), "{of_value}");
}

#[test]
fn stepping_by_line_goes_into_over_and_out() {
    let mut s = debugme();
    // At the start of main, line 38 (the structure): we advance line by line.
    run_to_function(&mut s, "main");
    let here = call(&mut s, cmd("frames"));
    assert_eq!(here["frames"][0]["function"], "main");
    let first = here["frames"][0]["line"].as_u64().unwrap();

    // `over` stays in main and advances one source line.
    let next = call(&mut s, cmd("step_source").with("mode", "over"));
    assert_eq!(next["function"], "main");
    assert!(next["line"].as_u64().unwrap() > first, "{next}");

    // We arrive at line 39, `CHECK(add(2, 3) == 5)`; `into` enters add.
    let mut guard = 0;
    loop {
        let at = call(&mut s, cmd("frames"));
        if at["frames"][0]["line"] == 39 || guard > 6 {
            break;
        }
        call(&mut s, cmd("step_source").with("mode", "over"));
        guard += 1;
    }
    let inside = call(&mut s, cmd("step_source").with("mode", "into"));
    assert_eq!(inside["function"], "add", "{inside}");
    assert_eq!(inside["line"], 15);
    assert_eq!(eval(&mut s, "a + b")["value"], "5");

    // `out` brings back to main, just after the call.
    let out = call(&mut s, cmd("step_source").with("mode", "out"));
    assert_eq!(out["function"], "main", "{out}");
    assert_eq!(out["line"], 39, "we return to the middle of the call line");
}

#[test]
fn stepping_over_a_call_runs_it_whole() {
    let mut s = debugme();
    call(
        &mut s,
        cmd("break_line")
            .with("file", "debugme.c")
            .with("line", 41u64),
    );
    call(&mut s, cmd("run").with("instructions", 5_000_000u64));
    let frames = call(&mut s, cmd("frames"));
    assert_eq!(frames["frames"][0]["line"], 41);
    // Line 41 calls factorial(5): `over` does not stop there.
    let next = call(&mut s, cmd("step_source").with("mode", "over"));
    assert_eq!(next["function"], "main");
    assert_eq!(next["line"], 42);
}

#[test]
fn a_program_runs_to_the_end_with_the_debugger_attached() {
    let mut s = debugme();
    let reply = call(&mut s, cmd("run").with("instructions", 5_000_000u64));
    assert_eq!(reply["stop"]["kind"], "exited", "{reply}");
    assert_eq!(
        reply["stop"]["code"], 0,
        "all the application's checks passed"
    );
}

#[test]
fn the_linked_application_exports_as_an_elf_for_gdb() {
    let mut s = debugme();
    let reply = call(&mut s, cmd("export_elf"));
    let elf = json::base64_decode(reply["elf"].as_str().unwrap()).unwrap();
    assert_eq!(&elf[..4], b"\x7fELF");
    assert_eq!(u16::from_le_bytes([elf[16], elf[17]]), 2, "ET_EXEC");
    assert_eq!(u16::from_le_bytes([elf[18], elf[19]]), 40, "EM_ARM");
    let contains = |needle: &str| elf.windows(needle.len()).any(|w| w == needle.as_bytes());
    for name in [
        "factorial",
        "global_counter",
        ".debug_info",
        ".debug_line",
        ".debug_frame",
        ".symtab",
    ] {
        assert!(contains(name), "{name} missing from the ELF");
    }
}

// ---- expressions: conversions, floats, multi-dimensional arrays, assignments, calls --------------

fn at_fill() -> Session {
    let mut s = debugme();
    run_to_function(&mut s, "fill");
    s
}

fn value(s: &mut Session, expr: &str) -> String {
    text(&eval(s, expr), "value")
}

#[test]
fn casts_convert_between_numbers_pointers_and_enumerations() {
    let mut s = at_fill();
    assert_eq!(value(&mut s, "(char)321"), "65 'A'");
    assert_eq!(value(&mut s, "(unsigned char)-1"), "255");
    assert_eq!(value(&mut s, "(short)70000"), "4464");
    assert_eq!(value(&mut s, "(unsigned short)-2"), "65534");
    assert_eq!(value(&mut s, "(int)3.9"), "3");
    assert_eq!(value(&mut s, "(float)7 / 2"), "3.5");
    assert_eq!(value(&mut s, "(_Bool)5"), "true");
    assert_eq!(value(&mut s, "(Color)5"), "GREEN");
    assert_eq!(value(&mut s, "(long long)base * 1000000000"), "10000000000");
    assert_eq!(eval(&mut s, "(unsigned int)-1")["type"], "unsigned int");
    // A pointer of one type to another, then what it points to.
    assert_eq!(value(&mut s, "*(int *)&global_counter"), "7");
    assert_eq!(value(&mut s, "*(uint8_t *)&words[0]"), "10");
    assert_eq!(value(&mut s, "((uint32_t *)words)[2]"), "30");
    assert_eq!(eval(&mut s, "(char *)shape")["type"], "char *");
    assert_eq!(eval(&mut s, "(void *)shape")["type"], "void *");
    assert_eq!(
        value(&mut s, "*(Point **)&shape"),
        eval(&mut s, "(Point *)shape")["value"].as_str().unwrap()
    );
    assert!(
        text(&s.handle(&cmd("eval").with("expr", "(Nothing)1")), "error")
            .contains("unknown symbol")
    );
}

#[test]
fn sizeof_gives_sizes_of_types_and_expressions() {
    let mut s = at_fill();
    assert_eq!(value(&mut s, "sizeof(Shape)"), "16");
    assert_eq!(value(&mut s, "sizeof(Point)"), "8");
    assert_eq!(value(&mut s, "sizeof(int)"), "4");
    assert_eq!(value(&mut s, "sizeof(char)"), "1");
    assert_eq!(value(&mut s, "sizeof(void *)"), "4");
    assert_eq!(value(&mut s, "sizeof(long long)"), "8");
    assert_eq!(value(&mut s, "sizeof grid"), "24");
    assert_eq!(value(&mut s, "sizeof(grid[0])"), "12");
    assert_eq!(value(&mut s, "sizeof(*shape)"), "16");
    assert_eq!(value(&mut s, "sizeof(grid) / sizeof(grid[0][0])"), "6");
}

#[test]
fn multidimensional_arrays_index_and_print() {
    let mut s = at_fill();
    assert_eq!(value(&mut s, "grid[1][2]"), "6");
    assert_eq!(value(&mut s, "grid[0][1] + grid[1][0]"), "6");
    assert_eq!(value(&mut s, "grid[1]"), "{4, 5, 6}");
    assert_eq!(value(&mut s, "grid"), "{{1, 2, 3}, {4, 5, 6}}");
    assert_eq!(eval(&mut s, "grid")["type"], "int [2][3]");
    assert_eq!(eval(&mut s, "grid[1]")["type"], "int [3]");
    assert_eq!(value(&mut s, "*grid[1]"), "4");
    assert_eq!(value(&mut s, "**grid"), "1");
    let described = call(&mut s, cmd("ptype").with("expr", "grid"));
    assert_eq!(described["type"], "int [2][3]");
}

#[test]
fn floating_point_values_read_and_compute() {
    let mut s = at_fill();
    assert_eq!(value(&mut s, "ratio"), "2.5");
    assert_eq!(value(&mut s, "wide"), "-0.125");
    assert_eq!(value(&mut s, "ratio * 2"), "5.0");
    assert_eq!(value(&mut s, "ratio + wide"), "2.375");
    assert_eq!(value(&mut s, "ratio > 2"), "1");
    assert_eq!(value(&mut s, "-ratio"), "-2.5");
    assert_eq!(value(&mut s, "(int)(ratio * 3)"), "7");
    assert_eq!(value(&mut s, "1.5e2"), "150.0");
    assert_eq!(value(&mut s, "2.5f * 2"), "5.0");
}

#[test]
fn operators_ternary_comma_and_character_literals() {
    let mut s = at_fill();
    assert_eq!(value(&mut s, "base & 6"), "2");
    assert_eq!(value(&mut s, "base | 5"), "15");
    assert_eq!(value(&mut s, "base ^ 3"), "9");
    assert_eq!(value(&mut s, "base > 5 ? 100 : 200"), "100");
    assert_eq!(value(&mut s, "base < 5 ? 100 : 200"), "200");
    assert_eq!(value(&mut s, "(1, 2, base)"), "10");
    assert_eq!(value(&mut s, "'A' + 1"), "66");
    assert_eq!(value(&mut s, "'\\n'"), "10");
    assert_eq!(value(&mut s, "'\\x41'"), "65");
    assert_eq!(value(&mut s, "~base & 0xff"), "245");
    assert_eq!(value(&mut s, "base << 2 | 1"), "41");
    assert_eq!(value(&mut s, "&grid[1][0] - &grid[0][0]"), "3");
}

#[test]
fn assignments_and_increments_change_the_program() {
    let mut s = at_fill();
    assert_eq!(value(&mut s, "base = 20"), "20");
    assert_eq!(value(&mut s, "base += 5"), "25");
    assert_eq!(value(&mut s, "base *= 2"), "50");
    assert_eq!(value(&mut s, "base >>= 1"), "25");
    assert_eq!(value(&mut s, "base++"), "25", "the value from before");
    assert_eq!(value(&mut s, "base"), "26");
    assert_eq!(value(&mut s, "++base"), "27");
    assert_eq!(value(&mut s, "base--"), "27");
    assert_eq!(value(&mut s, "words[1] = 99"), "99");
    assert_eq!(value(&mut s, "words"), "{10, 99, 30, 40}");
    assert_eq!(value(&mut s, "ratio = 1.25"), "1.25");
    assert_eq!(value(&mut s, "ratio *= 2"), "2.5");
    assert_eq!(value(&mut s, "shape->corner.y = -9"), "-9");
    assert_eq!(value(&mut s, "shape->color = BLUE"), "BLUE");
    assert_eq!(value(&mut s, "(uint8_t)(shape->flags[0] = 300)"), "44 ','");
    // A register too.
    assert_eq!(value(&mut s, "$r5 = 7"), "7");
    assert_eq!(call(&mut s, cmd("cpu"))["r"][5], 7);
    // The value is indeed the program's: fill uses base = 26 + 1.
    value(&mut s, "base = 10");
    call(
        &mut s,
        cmd("break_line")
            .with("file", "debugme.c")
            .with("line", 33u64),
    );
    call(&mut s, cmd("run").with("instructions", 5_000_000u64));
    assert_eq!(value(&mut s, "total"), "33");
}

#[test]
fn writing_the_flash_or_a_constant_is_refused_with_an_explanation() {
    let mut s = at_fill();
    for (expr, expected) in [
        ("*(int *)0x90570000 = 1", "Cannot access memory"),
        ("5 = 6", "cannot be modified"),
        ("shape->corner = 1", "a number, a pointer"),
        ("&base = 3", "cannot be modified"),
    ] {
        let reply = s.handle(&cmd("eval").with("expr", expr));
        assert_eq!(reply["ok"], false, "{expr}");
        assert!(
            text(&reply, "error").contains(expected),
            "{expr} -> {reply}"
        );
    }
}

#[test]
fn functions_of_the_application_can_be_called() {
    let mut s = at_fill();
    assert_eq!(value(&mut s, "twice(21)"), "42");
    assert_eq!(value(&mut s, "add(2, 3) * 10"), "50");
    assert_eq!(value(&mut s, "factorial(5)"), "120", "a recursive function");
    assert_eq!(value(&mut s, "twice(add(1, 2))"), "6", "calls nest");
    assert_eq!(
        value(&mut s, "chosen(4, 5)"),
        "9",
        "through a function pointer"
    );
    assert_eq!(value(&mut s, "(*chosen)(1, 1)"), "2");

    // A function that returns nothing: its effect stays, the processor is restored.
    let before = call(&mut s, cmd("cpu"));
    value(&mut s, "bump()");
    assert_eq!(value(&mut s, "global_counter"), "8");
    let after = call(&mut s, cmd("cpu"));
    assert_eq!(after["pc"], before["pc"]);
    assert_eq!(after["sp"], before["sp"]);
    assert_eq!(after["r"], before["r"]);
    // The program resumes where it was.
    call(
        &mut s,
        cmd("break_line")
            .with("file", "debugme.c")
            .with("line", 33u64),
    );
    call(&mut s, cmd("run").with("instructions", 5_000_000u64));
    assert_eq!(value(&mut s, "total"), "33");
}

#[test]
fn a_call_with_a_bad_callee_or_arguments_is_explained() {
    let mut s = at_fill();
    for (expr, expected) in [
        ("base(1)", "not a function"),
        ("nothing(1)", "unknown symbol"),
    ] {
        let reply = s.handle(&cmd("eval").with("expr", expr));
        assert_eq!(reply["ok"], false, "{expr}");
        assert!(
            text(&reply, "error").contains(expected)
                || text(&reply, "error").contains("not a function"),
            "{expr} -> {reply}"
        );
    }
}

#[test]
fn an_expression_that_changes_the_device_resets_the_history() {
    let mut s = at_fill();
    call(&mut s, cmd("history").with("action", "start"));
    call(&mut s, cmd("step"));
    call(&mut s, cmd("step"));
    value(&mut s, "base = 11");
    let status = call(&mut s, cmd("history"));
    assert_eq!(status["oldest"], status["current"], "{status}");
    // Reading changes nothing.
    call(&mut s, cmd("step"));
    let before = call(&mut s, cmd("history"));
    value(&mut s, "base + ratio");
    assert_eq!(call(&mut s, cmd("history")), before);
}
