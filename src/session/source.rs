//! The source code debugging commands: lines, stack, variables, expressions, line-by-line stepping.
//! They rely on the application's DWARF information (`crate::debuginfo`).

use std::sync::Arc;

use super::{Reply, Session, debug, number, text};
use crate::debuginfo::{CallArg, CallResult, Context, Target, locate, read_value};
use crate::debuginfo::{DebugInfo, Frame, Place, evaluate};
use crate::emulator::{Emulator, RunStop};
use crate::json::{Value, ValueExt};

/// The commands of this module.
pub(super) const COMMANDS: &[&str] = &[
    "debug_info",
    "line_at",
    "source_lines",
    "break_line",
    "unbreak_line",
    "break_function",
    "frames",
    "locals",
    "eval",
    "assign",
    "globals",
    "ptype",
    "step_source",
    "export_elf",
];

/// At most this number of instructions for a line step (an endless loop does not block the host).
const STEP_BUDGET: u64 = 20_000_000;

fn registers16(emu: &Emulator) -> [u32; 16] {
    let r = &emu.cpu.regs;
    let mut out = [0u32; 16];
    out[..13].copy_from_slice(&r.r);
    out[13] = r.sp;
    out[14] = r.lr;
    out[15] = r.pc & !1;
    out
}

fn read_memory(emu: &mut Emulator) -> impl FnMut(u32, usize) -> Option<Vec<u8>> + '_ {
    move |address, len| emu.device.memory.read_bytes(address, len as u32).ok()
}

/// The stack frames: with the call tables if there are any, otherwise only the current frame.
fn frames_of(emu: &mut Emulator, info: &DebugInfo, max: usize) -> Vec<Frame> {
    let regs = registers16(emu);
    let mut read = read_memory(emu);
    let frames = info.unwind(&regs, max, &mut read);
    if frames.is_empty() {
        vec![Frame {
            pc: regs[15],
            regs,
            cfa: None,
        }]
    } else {
        frames
    }
}

/// The address to look at to find the line and variables of a frame: the call one, not the return one.
fn lookup_pc(frame: &Frame, index: usize) -> u32 {
    if index == 0 {
        frame.pc
    } else {
        frame.pc.wrapping_sub(1)
    }
}

fn location_json(info: &DebugInfo, pc: u32) -> Value {
    let mut v = Value::object();
    if let Some(f) = info.function_at(pc) {
        v.set("function", f.display_name());
    }
    if let Some(row) = info.line_at(pc) {
        v.set("file", row.file);
        v.set(
            "path",
            info.files.get(row.file as usize).map_or("", String::as_str),
        );
        v.set("line", row.line);
        v.set("column", row.column);
    }
    v
}

fn frame_json(info: &DebugInfo, frame: &Frame, index: usize) -> Value {
    location_json(info, lookup_pc(frame, index))
        .with("index", index)
        .with("pc", frame.pc)
        .with("sp", frame.regs[13])
}

/// At most this number of instructions for a function call requested by an expression.
const CALL_BUDGET: u64 = 50_000_000;

/// The device as seen by expressions: read, write (except flash), registers, and calling the application's functions.
struct EmuTarget<'a> {
    emu: &'a mut Emulator,
    /// An expression modified the device: the history can no longer replay what precedes.
    dirty: bool,
}

impl Target for EmuTarget<'_> {
    fn read(&mut self, address: u32, len: usize) -> Option<Vec<u8>> {
        self.emu.device.memory.read_bytes(address, len as u32).ok()
    }

    fn write(&mut self, address: u32, data: &[u8]) -> bool {
        // Flash cannot be written from an expression (the simulated kernel alone programs it).
        if (0x9000_0000..0xa000_0000).contains(&address) {
            return false;
        }
        self.dirty = true;
        self.emu.device.memory.write_bytes(address, data).is_ok()
    }

    fn set_register(&mut self, index: usize, value: u32) -> bool {
        let r = &mut self.emu.cpu.regs;
        self.dirty = true;
        match index {
            0..=12 => r.r[index] = value,
            13 => r.sp = value & !3,
            14 => r.lr = value,
            15 => r.pc = value & !1,
            _ => return false,
        }
        true
    }

    fn call(&mut self, function: u32, args: &[CallArg]) -> Result<CallResult, String> {
        let emu = &mut *self.emu;
        let entry = emu.app().map(|a| a.entry & !1).ok_or("no application")?;
        let (cpu, kernel, resume) = (emu.cpu.clone(), emu.kernel.clone(), emu.resume_point());
        let result = (|| {
            // The arguments: integers in r0 to r3 then on the stack; floats in s0... and doubles in d0... (hardware floating-point ABI).
            let (mut next_r, mut next_s) = (0usize, 0usize);
            let (mut ints, mut stack): (Vec<(usize, u32)>, Vec<u32>) = (Vec::new(), Vec::new());
            let mut floats: Vec<(usize, u32)> = Vec::new();
            for arg in args {
                match *arg {
                    CallArg::Int(v) if next_r < 4 => {
                        ints.push((next_r, v));
                        next_r += 1;
                    }
                    CallArg::Int(v) => stack.push(v),
                    CallArg::Float(f) if next_s < 16 => {
                        floats.push((next_s, f.to_bits()));
                        next_s += 1;
                    }
                    CallArg::Double(d) if next_s < 15 => {
                        next_s += next_s % 2;
                        let bits = d.to_bits();
                        floats.push((next_s, bits as u32));
                        floats.push((next_s + 1, (bits >> 32) as u32));
                        next_s += 2;
                    }
                    _ => return Err("too many floating-point arguments".to_owned()),
                }
            }
            let mut sp = emu.cpu.regs.sp.wrapping_sub(256) & !7;
            if !stack.is_empty() {
                sp = sp.wrapping_sub(4 * stack.len() as u32) & !7;
                for (i, a) in stack.iter().enumerate() {
                    emu.device
                        .memory
                        .write_u32(sp + 4 * i as u32, *a)
                        .map_err(|e| e.to_string())?;
                }
            }
            let regs = &mut emu.cpu.regs;
            for (i, v) in ints {
                regs.r[i] = v;
            }
            for (i, bits) in floats {
                regs.s[i] = bits;
            }
            regs.sp = sp;
            // The function's return lands on an address where a breakpoint was set: the start of the application.
            regs.lr = entry | 1;
            regs.pc = function & !1;
            let had = emu.breakpoints().iter().any(|b| b.address == entry);
            if !had {
                emu.add_breakpoint(entry);
            }
            emu.set_resume_point(None);
            let start = emu.cpu.cycles;
            let mut outcome = Err("the call does not finish".to_owned());
            while emu.cpu.cycles - start < CALL_BUDGET {
                match emu.run(200_000) {
                    RunStop::Breakpoint { pc } if pc == entry => {
                        let r = &emu.cpu.regs;
                        outcome = Ok(CallResult {
                            r0: r.r[0],
                            r1: r.r[1],
                            s0: r.s[0],
                            s1: r.s[1],
                        });
                        break;
                    }
                    // Another breakpoint, the end of a frame, a virtual wait time: the call continues.
                    RunStop::Breakpoint { .. } | RunStop::Budget | RunStop::Frame => {}
                    RunStop::Sleep { ms } => emu.kernel.advance_time(u64::from(ms) * 1000),
                    RunStop::Fault(f) => {
                        outcome = Err(format!("the call caused a fault: {f:?}"));
                        break;
                    }
                    other => {
                        outcome = Err(format!("the call stopped: {other:?}"));
                        break;
                    }
                }
            }
            if !had {
                emu.remove_breakpoint(entry);
            }
            outcome
        })();
        // The processor and the kernel get their state back; memory keeps the effects of the call, as with GDB.
        emu.cpu = cpu;
        emu.kernel = kernel;
        emu.set_resume_point(resume);
        self.dirty = true;
        result
    }
}

/// Evaluates `body` with the context of frame `index`; also returns whether the device was modified.
fn with_context<T>(
    emu: &mut Emulator,
    info: &DebugInfo,
    frame: &Frame,
    index: usize,
    body: impl FnOnce(&mut Context<'_>, u32) -> T,
) -> (T, bool) {
    let pc = lookup_pc(frame, index);
    let fregs = emu.cpu.regs.s;
    let mut target = EmuTarget { emu, dirty: false };
    let mut ctx = Context {
        regs: frame.regs,
        fregs,
        cfa: frame.cfa,
        frame_base: None,
        memory: &mut target,
    };
    // The frame base: evaluated once for all the function's variables.
    if let Some(expr) = info.function_at(pc).and_then(|f| f.frame_base.clone())
        && let Ok(place) = locate(&expr, &mut ctx)
    {
        ctx.frame_base = match place {
            Place::Address(a) => Some(a),
            Place::Register(r) => ctx.regs.get(usize::from(r)).copied(),
            _ => None,
        };
    }
    let result = body(&mut ctx, pc);
    (result, target.dirty)
}

fn variable_json(
    info: &DebugInfo,
    var: &crate::debuginfo::Variable,
    pc: u32,
    ctx: &mut Context<'_>,
) -> Value {
    let value = match (var.location.at(pc), var.const_value) {
        (Some(expr), _) => match locate(expr, ctx) {
            Ok(place) => read_value(info, var.ty, place, ctx),
            Err(e) => crate::debuginfo::Value {
                ty: var.ty,
                type_name: info.type_name(var.ty),
                kind: crate::debuginfo::ValueKind::Unavailable(e),
                place: None,
                size: 0,
            },
        },
        (None, Some(c)) => crate::debuginfo::Value {
            ty: var.ty,
            type_name: info.type_name(var.ty),
            kind: crate::debuginfo::ValueKind::Int(c),
            place: None,
            size: 4,
        },
        (None, None) => crate::debuginfo::Value {
            ty: var.ty,
            type_name: info.type_name(var.ty),
            kind: crate::debuginfo::ValueKind::OptimizedOut,
            place: Some(Place::OptimizedOut),
            size: 0,
        },
    };
    value
        .to_json()
        .with("name", var.name.as_str())
        .with("param", var.is_param)
}

impl Session {
    fn debug_of(&mut self) -> Result<(&mut Emulator, Arc<DebugInfo>), String> {
        let emu = self.emu()?;
        let info = emu
            .debug_info()
            .ok_or("the application has no source code debug information (build with -g)")?;
        Ok((emu, info))
    }

    pub(super) fn source_command(&mut self, cmd: &str, req: &Value) -> Reply {
        if cmd == "debug_info" {
            let emu = self.emu()?;
            return Ok(match emu.debug_info() {
                None => Value::object().with("available", false),
                Some(info) => Value::object()
                    .with("available", true)
                    .with(
                        "files",
                        info.files
                            .iter()
                            .enumerate()
                            .map(|(i, p)| Value::object().with("id", i).with("path", p.as_str()))
                            .collect::<Vec<_>>(),
                    )
                    .with("functions", info.functions.len())
                    .with("globals", info.globals.len())
                    .with("lines", info.rows().len()),
            });
        }
        if cmd == "export_elf" {
            let emu = self.emu()?;
            let app = emu.app().ok_or("no application installed")?;
            return Ok(Value::object()
                .with("name", app.name.as_str())
                .with("elf", crate::json::base64_encode(&app.to_elf())));
        }
        let (emu, info) = self.debug_of()?;
        let file_of = |req: &Value| -> Result<u32, String> {
            if let Some(id) = req.get("file_id").and_then(Value::as_u32) {
                return Ok(id);
            }
            let name = text(req, "file")?;
            info.find_file(name)
                .ok_or_else(|| format!("unknown file: {name}"))
        };
        match cmd {
            "line_at" => {
                let address = number(req, "address")?;
                Ok(location_json(&info, address))
            }
            "source_lines" => {
                let file = file_of(req)?;
                let mut lines: Vec<u32> = info
                    .rows()
                    .iter()
                    .filter(|r| r.file == file && r.is_stmt && !r.end_sequence)
                    .map(|r| r.line)
                    .collect();
                lines.sort_unstable();
                lines.dedup();
                Ok(Value::object().with("file", file).with("lines", lines))
            }
            "break_line" | "unbreak_line" => {
                let file = file_of(req)?;
                let line = number(req, "line")?;
                let (resolved, addresses) = info.addresses_for_line(file, line);
                if addresses.is_empty() {
                    return Err(format!("no code at line {line} or after"));
                }
                let remove = cmd == "unbreak_line";
                for a in &addresses {
                    if remove {
                        emu.remove_breakpoint(*a);
                    } else {
                        emu.add_breakpoint(*a);
                    }
                }
                Ok(Value::object()
                    .with("line", resolved)
                    .with("addresses", addresses))
            }
            "break_function" => {
                let name = text(req, "name")?;
                let f = info
                    .function_named(name)
                    .ok_or_else(|| format!("unknown function: {name}"))?;
                let address = info.after_prologue(f);
                emu.add_breakpoint(address);
                Ok(location_json(&info, address).with("address", address))
            }
            "frames" => {
                let max = req
                    .get("max")
                    .and_then(Value::as_u32)
                    .unwrap_or(32)
                    .clamp(1, 256) as usize;
                let frames = frames_of(emu, &info, max);
                let mut list: Vec<Value> = Vec::new();
                for (i, f) in frames.iter().enumerate() {
                    let mut v = frame_json(&info, f, i);
                    // Code without debug information (a library built without `-g`): the symbol name.
                    if v.get("function").is_none()
                        && let Some((name, _, offset)) = emu.symbol_at(lookup_pc(f, i))
                    {
                        v.set(
                            "symbol",
                            format!("{}+{offset:#x}", crate::symbols::demangle(name)),
                        );
                    }
                    list.push(v);
                }
                // The call tables stop at the first code they do not describe: we then complete with the estimate
                // based on the stack's return addresses.
                let incomplete = frames.len() <= 2
                    && frames.last().is_some_and(|f| {
                        info.function_at(lookup_pc(f, frames.len() - 1)).is_none()
                    });
                let mut estimated = false;
                if incomplete {
                    let guess = debug::backtrace(emu, max);
                    if let Some(items) = guess.get("frames").and_then(Value::as_array) {
                        let known: Vec<u32> = frames.iter().map(|f| f.pc).collect();
                        for item in items.iter().skip(1) {
                            let pc = item.get("return").and_then(Value::as_u32).unwrap_or(0);
                            if known.contains(&pc) {
                                continue;
                            }
                            let address = item.get("address").and_then(Value::as_u32).unwrap_or(pc);
                            let mut v = location_json(&info, address)
                                .with("index", list.len())
                                .with("pc", pc)
                                .with("estimated", true);
                            if let Some(sym) = item.get("symbol").and_then(Value::as_str) {
                                v.set("symbol", sym);
                            }
                            list.push(v);
                            estimated = true;
                        }
                    }
                }
                Ok(Value::object()
                    .with("frames", list)
                    .with("estimated", estimated))
            }
            "locals" | "eval" | "assign" | "ptype" | "globals" => {
                let index = req.get("frame").and_then(Value::as_u32).unwrap_or(0) as usize;
                let frames = frames_of(emu, &info, index + 1);
                let frame = *frames.get(index).ok_or("no such frame")?;
                let function = info.function_at(lookup_pc(&frame, index));
                let fb = function.and_then(|f| f.frame_base.clone());
                // An expression can modify the device (assignment, call): the history then restarts from there.
                let (reply, dirty): (Reply, bool) = match cmd {
                    "locals" => with_context(emu, &info, &frame, index, |ctx, pc| {
                        let vars = info.visible_locals(pc);
                        let mut params = Vec::new();
                        let mut locals = Vec::new();
                        for v in vars {
                            let j = variable_json(&info, v, pc, ctx);
                            if v.is_param {
                                params.push(j)
                            } else {
                                locals.push(j)
                            }
                        }
                        Ok(Value::object()
                            .with("params", params)
                            .with("locals", locals))
                    }),
                    "globals" => {
                        let query = req
                            .get("query")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_lowercase();
                        with_context(emu, &info, &frame, index, |ctx, pc| {
                            let list: Vec<Value> = info
                                .globals
                                .iter()
                                .filter(|g| g.name.to_lowercase().contains(&query))
                                .take(200)
                                .map(|g| variable_json(&info, g, pc, ctx))
                                .collect();
                            Ok(Value::object().with("globals", list))
                        })
                    }
                    "eval" => {
                        let expr = text(req, "expr")?;
                        with_context(emu, &info, &frame, index, |ctx, pc| {
                            evaluate(&info, expr, pc, ctx, fb.as_deref())
                                .map(|v| v.to_json())
                                .map_err(|e| e.to_string())
                        })
                    }
                    "ptype" => {
                        let expr = text(req, "expr")?;
                        // First a type or structure name, then an expression.
                        if let Some(t) = find_type(&info, expr) {
                            return Ok(Value::object().with("type", describe_type(&info, t)));
                        }
                        with_context(emu, &info, &frame, index, |ctx, pc| {
                            let v = evaluate(&info, expr, pc, ctx, fb.as_deref())
                                .map_err(|e| e.to_string())?;
                            Ok(Value::object().with(
                                "type",
                                v.ty.map_or_else(
                                    || v.type_name.clone(),
                                    |t| describe_type(&info, t),
                                ),
                            ))
                        })
                    }
                    _ => {
                        // assign: `expr = value`, with the expression syntax.
                        let expr = text(req, "expr")?;
                        let new = req.get("value").ok_or("missing field `value`")?;
                        let literal = match (new.as_i64(), new.as_f64()) {
                            (Some(n), _) => n.to_string(),
                            (_, Some(f)) => format!("{f:?}"),
                            _ => return Err("a numeric value is expected".into()),
                        };
                        let assignment = format!("({expr}) = {literal}");
                        with_context(emu, &info, &frame, index, |ctx, pc| {
                            evaluate(&info, &assignment, pc, ctx, fb.as_deref())
                                .map(|v| {
                                    let mut reply = Value::object().with("size", v.size);
                                    if let Some(Place::Address(a)) = v.place {
                                        reply.set("address", a);
                                    }
                                    reply.with("value", v.summary())
                                })
                                .map_err(|e| e.to_string())
                        })
                    }
                };
                if dirty {
                    self.history_reset();
                }
                reply
            }
            "step_source" => self.step_source(req),
            _ => Err(format!("unknown command: {cmd}")),
        }
    }

    /// A line step: `into` (enters functions), `over` (runs them whole), `out` (until the function returns).
    fn step_source(&mut self, req: &Value) -> Reply {
        let mode = req
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("over")
            .to_owned();
        if !matches!(mode.as_str(), "into" | "over" | "out") {
            return Err(format!("unknown mode: {mode} (into, over, out)"));
        }
        self.history_fork();
        let (emu, info) = self.debug_of()?;
        let start_cycles = emu.cpu.cycles;
        let start_frames = frames_of(emu, &info, 2);
        let start_pc = emu.cpu.regs.pc & !1;
        let start_line = info.line_at(start_pc).map(|r| (r.file, r.line));
        let start_cfa = start_frames.first().and_then(|f| f.cfa);
        let start_function = info.function_at(start_pc).map(|f| f.low);
        let mut stop = RunStop::Budget;
        let mut outcome = "line";

        // Reach the return address of the current frame, when the stack is back to the calling frame.
        let run_to_return = |emu: &mut Emulator, ret: u32, min_sp: u32| -> Option<RunStop> {
            let had = emu.breakpoints().iter().any(|b| b.address == ret);
            if !had {
                emu.add_breakpoint(ret);
            }
            let mut result = None;
            while emu.cpu.cycles - start_cycles < STEP_BUDGET {
                let s = emu.run(500_000);
                match s {
                    RunStop::Breakpoint { pc } if pc == ret && emu.cpu.regs.sp >= min_sp => break,
                    RunStop::Breakpoint { .. } | RunStop::Budget => {}
                    other => {
                        result = Some(other);
                        break;
                    }
                }
            }
            if !had {
                emu.remove_breakpoint(ret);
            }
            result
        };

        if mode == "out" {
            let Some(caller) = start_frames.get(1) else {
                return Err("no calling function (top of the stack)".into());
            };
            let cfa = start_frames[0].cfa.unwrap_or(emu.cpu.regs.sp);
            if let Some(s) = run_to_return(emu, caller.pc, cfa) {
                stop = s;
                outcome = "stopped";
            }
        } else {
            let mut steps = 0u64;
            loop {
                if emu.cpu.cycles - start_cycles >= STEP_BUDGET {
                    outcome = "budget";
                    break;
                }
                let pc = emu.cpu.regs.pc & !1;
                let is_call = is_call_at(emu, pc);
                let sp_before = emu.cpu.regs.sp;
                stop = emu.step();
                steps += 1;
                match stop {
                    RunStop::Budget | RunStop::Frame => {}
                    RunStop::Sleep { ms } => {
                        emu.kernel.advance_time(u64::from(ms) * 1000);
                    }
                    RunStop::WaitEvent { .. } => {
                        outcome = "waiting";
                        break;
                    }
                    _ => {
                        outcome = "stopped";
                        break;
                    }
                }
                let now = emu.cpu.regs.pc & !1;
                // A call: `over` lets it finish; `into` enters it only if there are lines (otherwise it lets it finish too).
                if is_call && now != pc.wrapping_add(4) && now != pc.wrapping_add(2) {
                    let enters_known = info.function_at(now).is_some();
                    if mode == "over" || !enters_known {
                        let ret = emu.cpu.regs.lr & !1;
                        if let Some(s) = run_to_return(emu, ret, sp_before) {
                            stop = s;
                            outcome = "stopped";
                            break;
                        }
                    } else {
                        // In the function: we run to the first line after the prologue.
                        if let Some(f) = info.function_at(now) {
                            let target = info.after_prologue(f);
                            if target != now {
                                let had = emu.breakpoints().iter().any(|b| b.address == target);
                                if !had {
                                    emu.add_breakpoint(target);
                                }
                                let s = emu.run(STEP_BUDGET);
                                if !had {
                                    emu.remove_breakpoint(target);
                                }
                                if !matches!(s, RunStop::Breakpoint { .. }) {
                                    stop = s;
                                    outcome = "stopped";
                                }
                            }
                            break;
                        }
                    }
                }
                let now = emu.cpu.regs.pc & !1;
                if let Some(row) = info.line_at(now)
                    && row.address == now
                    && row.is_stmt
                {
                    let line = (row.file, row.line);
                    let cfa = frames_of(emu, &info, 1).first().and_then(|f| f.cfa);
                    let same_function = info.function_at(now).map(|f| f.low) == start_function;
                    // New line in the same function, or return into the caller (different frame).
                    if Some(line) != start_line || !same_function || cfa != start_cfa {
                        break;
                    }
                }
                if steps > STEP_BUDGET {
                    outcome = "budget";
                    break;
                }
            }
        }
        let pc = emu.cpu.regs.pc & !1;
        let reply = location_json(&info, pc)
            .with("pc", pc)
            .with("outcome", outcome)
            .with("stop", debug::stop_json(emu, &stop))
            .with("instructions", emu.cpu.cycles - start_cycles)
            .with("time_ms", emu.time_us() / 1000);
        self.history_tick();
        Ok(reply)
    }
}

/// Is the instruction at `pc` a call (`bl`, `blx`)?
fn is_call_at(emu: &mut Emulator, pc: u32) -> bool {
    let memory = &mut emu.device.memory;
    let mut read = |a: u32| {
        let b = memory.read_bytes(a, 2).ok()?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    };
    crate::cpu::disassemble(&mut read, pc, 1)
        .first()
        .is_some_and(|l| l.mnemonic.starts_with("bl"))
}

fn find_type(info: &DebugInfo, name: &str) -> Option<usize> {
    let wanted = name.trim();
    let bare = wanted
        .strip_prefix("struct ")
        .or_else(|| wanted.strip_prefix("union "))
        .or_else(|| wanted.strip_prefix("enum "))
        .unwrap_or(wanted);
    (0..info.type_count()).find(|&i| {
        info.ty(i).name.as_deref() == Some(bare)
            && !matches!(info.ty(i).kind, crate::debuginfo::TypeKind::Unknown)
    })
}

/// The description of a type, like `ptype`: the fields of a structure, the values of an enumeration.
fn describe_type(info: &DebugInfo, id: usize) -> String {
    use crate::debuginfo::TypeKind;
    let stripped = info.strip(id);
    let t = info.ty(stripped);
    match &t.kind {
        TypeKind::Struct { fields, union, .. } => {
            let mut s = format!(
                "{} {} {{\n",
                if *union { "union" } else { "struct" },
                t.name.as_deref().unwrap_or("")
            );
            for f in fields {
                s += &format!(
                    "    {} {};  /* +{} */\n",
                    info.type_name(Some(f.ty)),
                    f.name,
                    f.offset
                );
            }
            s + &format!("}} /* {} bytes */", info.size_of(stripped))
        }
        TypeKind::Enum { variants, .. } => {
            let list: Vec<String> = variants.iter().map(|(n, v)| format!("{n} = {v}")).collect();
            format!(
                "enum {} {{{}}}",
                t.name.as_deref().unwrap_or(""),
                list.join(", ")
            )
        }
        _ => info.type_name(Some(id)),
    }
}
