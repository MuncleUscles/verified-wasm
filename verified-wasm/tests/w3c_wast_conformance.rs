//! Official Upstream W3C `WebAssembly/spec` (`wg-2.0` Core 2.0) `.wast` Conformance Suite Runner.
//! Executes all vendored W3C Core 2.0 `.wast` files (`verifier/w3c_wast/core/**/*.wast`, including
//! `simd/*.wast`) natively on BOTH Stage-2 Rattle Interpreter AND Stage-3 Rattle `W^X` x86-64 JIT
//! with ZERO external fallback engine.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use verified_wasm::{Config, Engine, ExecMode, Module, Value, WasmStore};
use wast::core::{AbstractHeapType, HeapType, NanPattern, V128Pattern, WastArgCore, WastRetCore};
use wast::{QuoteWat, Wast, WastArg, WastDirective, WastExecute, WastRet, Wat};

const WAST_CALL_FUEL: u64 = 50_000_000;

fn collect_wast_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|x| x.path())).collect();
        paths.sort();
        for p in paths {
            if p.is_dir() {
                collect_wast_files(&p, out);
            } else if p.extension().and_then(|s| s.to_str()) == Some("wast") {
                out.push(p);
            }
        }
    }
}

fn parse_arg(arg: &WastArg<'_>) -> Result<Value, String> {
    match arg {
        WastArg::Core(c) => match c {
            WastArgCore::I32(v) => Ok(Value::I32(*v)),
            WastArgCore::I64(v) => Ok(Value::I64(*v)),
            WastArgCore::F32(f) => Ok(Value::F32Bits(f.bits)),
            WastArgCore::F64(f) => Ok(Value::F64Bits(f.bits)),
            WastArgCore::V128(v) => Ok(Value::V128(v.to_le_bytes())),
            WastArgCore::RefNull(ht) => match ht {
                HeapType::Abstract { ty: AbstractHeapType::Func, .. } => Ok(Value::FuncRef(None)),
                HeapType::Abstract { ty: AbstractHeapType::Extern, .. } => Ok(Value::ExternRef(None)),
                other => Err(format!("unsupported ref.null heaptype: {other:?}")),
            },
            WastArgCore::RefExtern(n) => Ok(Value::ExternRef(Some(*n))),
            other => Err(format!("unsupported WastArgCore: {other:?}")),
        },
        other => Err(format!("unsupported non-core WastArg: {other:?}")),
    }
}

fn parse_args(args: &[WastArg<'_>]) -> Result<Vec<Value>, String> {
    args.iter().map(parse_arg).collect()
}

fn f32_matches_nan_pat(actual_bits: u32, pat: &NanPattern<wast::token::F32>) -> bool {
    match pat {
        NanPattern::Value(v) => actual_bits == v.bits,
        NanPattern::CanonicalNan => (actual_bits & 0x7FFF_FFFF) == 0x7FC0_0000,
        NanPattern::ArithmeticNan => {
            (actual_bits & 0x7F80_0000) == 0x7F80_0000 && (actual_bits & 0x0040_0000) != 0
        }
    }
}

fn f64_matches_nan_pat(actual_bits: u64, pat: &NanPattern<wast::token::F64>) -> bool {
    match pat {
        NanPattern::Value(v) => actual_bits == v.bits,
        NanPattern::CanonicalNan => (actual_bits & 0x7FFF_FFFF_FFFF_FFFF) == 0x7FF8_0000_0000_0000,
        NanPattern::ArithmeticNan => {
            (actual_bits & 0x7FF0_0000_0000_0000) == 0x7FF0_0000_0000_0000
                && (actual_bits & 0x0008_0000_0000_0000) != 0
        }
    }
}

fn matches_core_ret(actual: &Value, expected: &WastRetCore<'_>) -> bool {
    match (actual, expected) {
        (Value::I32(a), WastRetCore::I32(e)) => a == e,
        (Value::I64(a), WastRetCore::I64(e)) => a == e,
        (Value::F32Bits(a), WastRetCore::F32(pat)) => f32_matches_nan_pat(*a, pat),
        (Value::F64Bits(a), WastRetCore::F64(pat)) => f64_matches_nan_pat(*a, pat),
        (Value::V128(bytes), WastRetCore::V128(vpat)) => match vpat {
            V128Pattern::I8x16(lanes) => {
                let mut exp = [0u8; 16];
                for i in 0..16 {
                    exp[i] = lanes[i] as u8;
                }
                bytes == &exp
            }
            V128Pattern::I16x8(lanes) => {
                for i in 0..8 {
                    let got = i16::from_le_bytes([bytes[i * 2], bytes[i * 2 + 1]]);
                    if got != lanes[i] {
                        return false;
                    }
                }
                true
            }
            V128Pattern::I32x4(lanes) => {
                for i in 0..4 {
                    let got = i32::from_le_bytes([
                        bytes[i * 4],
                        bytes[i * 4 + 1],
                        bytes[i * 4 + 2],
                        bytes[i * 4 + 3],
                    ]);
                    if got != lanes[i] {
                        return false;
                    }
                }
                true
            }
            V128Pattern::I64x2(lanes) => {
                for i in 0..2 {
                    let mut b = [0u8; 8];
                    b.copy_from_slice(&bytes[i * 8..i * 8 + 8]);
                    if i64::from_le_bytes(b) != lanes[i] {
                        return false;
                    }
                }
                true
            }
            V128Pattern::F32x4(pats) => {
                for i in 0..4 {
                    let got = u32::from_le_bytes([
                        bytes[i * 4],
                        bytes[i * 4 + 1],
                        bytes[i * 4 + 2],
                        bytes[i * 4 + 3],
                    ]);
                    if !f32_matches_nan_pat(got, &pats[i]) {
                        return false;
                    }
                }
                true
            }
            V128Pattern::F64x2(pats) => {
                for i in 0..2 {
                    let mut b = [0u8; 8];
                    b.copy_from_slice(&bytes[i * 8..i * 8 + 8]);
                    let got = u64::from_le_bytes(b);
                    if !f64_matches_nan_pat(got, &pats[i]) {
                        return false;
                    }
                }
                true
            }
        },
        (Value::FuncRef(None), WastRetCore::RefNull(None)) => true,
        (
            Value::FuncRef(None),
            WastRetCore::RefNull(Some(HeapType::Abstract {
                ty: AbstractHeapType::Func,
                ..
            })),
        ) => true,
        (Value::ExternRef(None), WastRetCore::RefNull(None)) => true,
        (
            Value::ExternRef(None),
            WastRetCore::RefNull(Some(HeapType::Abstract {
                ty: AbstractHeapType::Extern,
                ..
            })),
        ) => true,
        (Value::ExternRef(Some(a)), WastRetCore::RefExtern(Some(e))) => a == e,
        (Value::ExternRef(Some(_)), WastRetCore::RefExtern(None)) => true,
        (Value::FuncRef(Some(_)), WastRetCore::RefFunc(_)) => true,
        (v, WastRetCore::Either(alts)) => alts.iter().any(|alt| matches_core_ret(v, alt)),
        _ => false,
    }
}

fn matches_rets(actual: &[Value], expected: &[WastRet<'_>]) -> bool {
    if actual.len() != expected.len() {
        return false;
    }
    for (a, e) in actual.iter().zip(expected.iter()) {
        match e {
            WastRet::Core(ce) => {
                if !matches_core_ret(a, ce) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

fn quote_wat_id<'a>(q: &QuoteWat<'a>) -> Option<&'a str> {
    match q {
        QuoteWat::Wat(Wat::Module(m)) => m.id.map(|id| id.name()),
        _ => None,
    }
}

#[derive(Default, Debug)]
struct FileStats {
    directives: usize,
    modules: usize,
    assert_return: usize,
    assert_trap: usize,
    assert_exhaustion: usize,
    assert_unlinkable: usize,
    assert_invalid: usize,
    assert_malformed: usize,
    failures: Vec<String>,
}

fn run_one_wast(path: &Path, eng: &Engine) -> FileStats {
    let mut st = FileStats::default();
    let rel = path.file_name().and_then(|s| s.to_str()).unwrap_or("?");
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            st.failures.push(format!("{rel}: read error: {e}"));
            return st;
        }
    };
    let mut lexer = wast::lexer::Lexer::new(&text);
    lexer.allow_confusing_unicode(true);
    let buf = match wast::parser::ParseBuffer::new_with_lexer(lexer) {
        Ok(b) => b,
        Err(e) => {
            st.failures.push(format!("{rel}: lex error: {e}"));
            return st;
        }
    };
    let ast = match wast::parser::parse::<Wast>(&buf) {
        Ok(a) => a,
        Err(e) => {
            st.failures.push(format!("{rel}: parse error: {e}"));
            return st;
        }
    };

    let mut store_i = WasmStore::new(eng, true).expect("store_i");
    let mut store_j = WasmStore::new(eng, true).expect("store_j");
    let mut cur_inst: Option<(u32, u32)> = None;
    let mut named_insts: HashMap<String, (u32, u32)> = HashMap::new();
    let mut defined_mods: HashMap<String, Vec<u8>> = HashMap::new();

    for dir in ast.directives {
        st.directives += 1;
        let line = dir.span().linecol_in(&text).0 + 1;
        match dir {
            WastDirective::Module(mut qwat) => {
                st.modules += 1;
                let id_opt = quote_wat_id(&qwat).map(|s| s.to_string());
                let wasm = match qwat.encode() {
                    Ok(w) => w,
                    Err(e) => {
                        st.failures.push(format!("{rel}:{line} Module encode failed: {e}"));
                        continue;
                    }
                };
                match (store_i.instantiate(&wasm), store_j.instantiate(&wasm)) {
                    (Ok(ii), Ok(ij)) => {
                        cur_inst = Some((ii, ij));
                        if let Some(name) = id_opt {
                            named_insts.insert(name, (ii, ij));
                        }
                    }
                    (ri, rj) => {
                        st.failures.push(format!(
                            "{rel}:{line} Module instantiate failed: interp={ri:?}, jit={rj:?}"
                        ));
                    }
                }
            }
            WastDirective::ModuleDefinition(mut qwat) => {
                let id_opt = quote_wat_id(&qwat).map(|s| s.to_string());
                match qwat.encode() {
                    Ok(wasm) => {
                        if let Err(e) = Module::validate(eng, &wasm) {
                            st.failures.push(format!("{rel}:{line} ModuleDefinition validate failed: {e}"));
                        } else if let Some(name) = id_opt {
                            defined_mods.insert(name, wasm);
                        }
                    }
                    Err(e) => st.failures.push(format!("{rel}:{line} ModuleDefinition encode failed: {e}")),
                }
            }
            WastDirective::ModuleInstance { instance, module, .. } => {
                if let Some(m_id) = module {
                    if let Some(wasm) = defined_mods.get(m_id.name()).cloned() {
                        match (store_i.instantiate(&wasm), store_j.instantiate(&wasm)) {
                            (Ok(ii), Ok(ij)) => {
                                cur_inst = Some((ii, ij));
                                if let Some(inst_name) = instance {
                                    named_insts.insert(inst_name.name().to_string(), (ii, ij));
                                }
                            }
                            (ri, rj) => st.failures.push(format!(
                                "{rel}:{line} ModuleInstance failed: interp={ri:?}, jit={rj:?}"
                            )),
                        }
                    }
                }
            }
            WastDirective::Register { name, module, .. } => {
                let pair = match module {
                    Some(id) => named_insts.get(id.name()).copied(),
                    None => cur_inst,
                };
                match pair {
                    Some((ii, ij)) => {
                        if let Err(e) = store_i.register(name, ii) {
                            st.failures.push(format!("{rel}:{line} register interp `{name}` failed: {e}"));
                        }
                        if let Err(e) = store_j.register(name, ij) {
                            st.failures.push(format!("{rel}:{line} register jit `{name}` failed: {e}"));
                        }
                    }
                    None => st.failures.push(format!("{rel}:{line} register `{name}` has no active instance")),
                }
            }
            WastDirective::Invoke(inv) => {
                let pair = match inv.module {
                    Some(id) => named_insts.get(id.name()).copied(),
                    None => cur_inst,
                };
                let Ok(args) = parse_args(&inv.args) else {
                    st.failures.push(format!("{rel}:{line} Invoke arg parse failed"));
                    continue;
                };
                if let Some((ii, ij)) = pair {
                    let ri = store_i.call_multi_with_mode(ii, inv.name, &args, WAST_CALL_FUEL, ExecMode::Interpreter);
                    let rj = store_j.call_multi_with_mode(ij, inv.name, &args, WAST_CALL_FUEL, ExecMode::VerifiedJit);
                    match (ri, rj) {
                        (Ok(a), Ok(b)) if a.trap.is_none() && b.trap.is_none() => {}
                        (a, b) => st.failures.push(format!(
                            "{rel}:{line} Invoke `{}` failed: interp={a:?}, jit={b:?}",
                            inv.name
                        )),
                    }
                } else {
                    st.failures.push(format!("{rel}:{line} Invoke `{}` without module", inv.name));
                }
            }
            WastDirective::AssertReturn { exec, results, .. } => {
                st.assert_return += 1;
                match exec {
                    WastExecute::Invoke(inv) => {
                        let pair = match inv.module {
                            Some(id) => named_insts.get(id.name()).copied(),
                            None => cur_inst,
                        };
                        let Ok(args) = parse_args(&inv.args) else {
                            st.failures.push(format!("{rel}:{line} AssertReturn arg parse failed"));
                            continue;
                        };
                        let Some((ii, ij)) = pair else {
                            st.failures.push(format!("{rel}:{line} AssertReturn `{}` without instance", inv.name));
                            continue;
                        };
                        let ri = store_i.call_multi_with_mode(ii, inv.name, &args, WAST_CALL_FUEL, ExecMode::Interpreter);
                        let rj = store_j.call_multi_with_mode(ij, inv.name, &args, WAST_CALL_FUEL, ExecMode::VerifiedJit);
                        match (ri, rj) {
                            (Ok(a), Ok(b)) => {
                                if a.trap.is_some() || !matches_rets(&a.values, &results) {
                                    st.failures.push(format!(
                                        "{rel}:{line} AssertReturn INTERP mismatch on `{}`: got {:?} (trap={:?}), expected {:?}",
                                        inv.name, a.values, a.trap, results
                                    ));
                                }
                                if b.trap.is_some() || !matches_rets(&b.values, &results) {
                                    st.failures.push(format!(
                                        "{rel}:{line} AssertReturn JIT mismatch on `{}`: got {:?} (trap={:?}), expected {:?}",
                                        inv.name, b.values, b.trap, results
                                    ));
                                }
                            }
                            (a, b) => st.failures.push(format!(
                                "{rel}:{line} AssertReturn `{}` error: interp={a:?}, jit={b:?}",
                                inv.name
                            )),
                        }
                    }
                    WastExecute::Get { module, global, .. } => {
                        let pair = match module {
                            Some(id) => named_insts.get(id.name()).copied(),
                            None => cur_inst,
                        };
                        let Some((ii, ij)) = pair else {
                            st.failures.push(format!("{rel}:{line} Get `{global}` without instance"));
                            continue;
                        };
                        match (store_i.get_global(ii, global), store_j.get_global(ij, global)) {
                            (Ok(vi), Ok(vj)) => {
                                if !matches_rets(&[vi], &results) {
                                    st.failures.push(format!(
                                        "{rel}:{line} Get INTERP `{global}` mismatch: got {vi:?}, expected {results:?}"
                                    ));
                                }
                                if !matches_rets(&[vj], &results) {
                                    st.failures.push(format!(
                                        "{rel}:{line} Get JIT `{global}` mismatch: got {vj:?}, expected {results:?}"
                                    ));
                                }
                            }
                            (gi, gj) => st.failures.push(format!(
                                "{rel}:{line} Get `{global}` error: interp={gi:?}, jit={gj:?}"
                            )),
                        }
                    }
                    WastExecute::Wat(mut wat) => match wat.encode() {
                        Ok(wasm) => {
                            if let Err(e) = store_i.instantiate(&wasm) {
                                st.failures.push(format!("{rel}:{line} AssertReturn(Wat) interp failed: {e}"));
                            }
                            if let Err(e) = store_j.instantiate(&wasm) {
                                st.failures.push(format!("{rel}:{line} AssertReturn(Wat) jit failed: {e}"));
                            }
                        }
                        Err(e) => st.failures.push(format!("{rel}:{line} AssertReturn(Wat) encode failed: {e}")),
                    },
                }
            }
            WastDirective::AssertTrap { exec, message, .. } => {
                st.assert_trap += 1;
                match exec {
                    WastExecute::Invoke(inv) => {
                        let pair = match inv.module {
                            Some(id) => named_insts.get(id.name()).copied(),
                            None => cur_inst,
                        };
                        let Ok(args) = parse_args(&inv.args) else {
                            st.failures.push(format!("{rel}:{line} AssertTrap arg parse failed"));
                            continue;
                        };
                        let Some((ii, ij)) = pair else {
                            st.failures.push(format!("{rel}:{line} AssertTrap `{}` without instance", inv.name));
                            continue;
                        };
                        let ri = store_i.call_multi_with_mode(ii, inv.name, &args, WAST_CALL_FUEL, ExecMode::Interpreter);
                        let rj = store_j.call_multi_with_mode(ij, inv.name, &args, WAST_CALL_FUEL, ExecMode::VerifiedJit);
                        match ri {
                            Ok(ref a) if a.trap.is_some() => {}
                            other => st.failures.push(format!(
                                "{rel}:{line} AssertTrap INTERP `{}` (`{message}`) did not trap: {other:?}",
                                inv.name
                            )),
                        }
                        match rj {
                            Ok(ref b) if b.trap.is_some() => {}
                            other => st.failures.push(format!(
                                "{rel}:{line} AssertTrap JIT `{}` (`{message}`) did not trap: {other:?}",
                                inv.name
                            )),
                        }
                    }
                    WastExecute::Wat(mut wat) => match wat.encode() {
                        Ok(wasm) => {
                            let ri = store_i.instantiate(&wasm);
                            let rj = store_j.instantiate(&wasm);
                            if !matches!(ri, Err(ref e) if e.instantiation_trap().is_some()) {
                                st.failures.push(format!(
                                    "{rel}:{line} AssertTrap(module) INTERP (`{message}`) expected instantiation trap, got {ri:?}"
                                ));
                            }
                            if !matches!(rj, Err(ref e) if e.instantiation_trap().is_some()) {
                                st.failures.push(format!(
                                    "{rel}:{line} AssertTrap(module) JIT (`{message}`) expected instantiation trap, got {rj:?}"
                                ));
                            }
                        }
                        Err(e) => st.failures.push(format!("{rel}:{line} AssertTrap(module) encode err: {e}")),
                    },
                    other => st.failures.push(format!("{rel}:{line} unsupported AssertTrap exec: {other:?}")),
                }
            }
            WastDirective::AssertExhaustion { call, message, .. } => {
                st.assert_exhaustion += 1;
                let pair = match call.module {
                    Some(id) => named_insts.get(id.name()).copied(),
                    None => cur_inst,
                };
                let Ok(args) = parse_args(&call.args) else {
                    st.failures.push(format!("{rel}:{line} AssertExhaustion arg parse failed"));
                    continue;
                };
                if let Some((ii, ij)) = pair {
                    let ri = store_i.call_multi_with_mode(ii, call.name, &args, WAST_CALL_FUEL, ExecMode::Interpreter);
                    let rj = store_j.call_multi_with_mode(ij, call.name, &args, WAST_CALL_FUEL, ExecMode::VerifiedJit);
                    if !matches!(ri, Ok(ref a) if a.trap.is_some()) {
                        st.failures.push(format!(
                            "{rel}:{line} AssertExhaustion INTERP `{}` (`{message}`) did not trap: {ri:?}",
                            call.name
                        ));
                    }
                    if !matches!(rj, Ok(ref b) if b.trap.is_some()) {
                        st.failures.push(format!(
                            "{rel}:{line} AssertExhaustion JIT `{}` (`{message}`) did not trap: {rj:?}",
                            call.name
                        ));
                    }
                }
            }
            WastDirective::AssertUnlinkable { mut module, message, .. } => {
                st.assert_unlinkable += 1;
                match module.encode() {
                    Ok(wasm) => {
                        let ri = store_i.instantiate(&wasm);
                        let rj = store_j.instantiate(&wasm);
                        if !matches!(ri, Err(ref e) if e.is_unlinkable()) {
                            st.failures.push(format!(
                                "{rel}:{line} AssertUnlinkable INTERP (`{message}`) expected unlinkable, got {ri:?}"
                            ));
                        }
                        if !matches!(rj, Err(ref e) if e.is_unlinkable()) {
                            st.failures.push(format!(
                                "{rel}:{line} AssertUnlinkable JIT (`{message}`) expected unlinkable, got {rj:?}"
                            ));
                        }
                    }
                    Err(e) => st.failures.push(format!("{rel}:{line} AssertUnlinkable encode err: {e}")),
                }
            }
            WastDirective::AssertInvalid { mut module, message, .. } => {
                st.assert_invalid += 1;
                if let Ok(wasm) = module.encode() {
                    if Module::validate(eng, &wasm).is_ok() {
                        st.failures.push(format!(
                            "{rel}:{line} AssertInvalid (`{message}`) unexpectedly VALIDATED!"
                        ));
                    }
                }
            }
            WastDirective::AssertMalformed { mut module, message, .. } => {
                st.assert_malformed += 1;
                if let Ok(wasm) = module.encode() {
                    if Module::validate(eng, &wasm).is_ok() {
                        st.failures.push(format!(
                            "{rel}:{line} AssertMalformed (`{message}`) unexpectedly VALIDATED!"
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    st
}

#[test]
fn test_official_w3c_core20_wast_suite_interp_and_jit() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let wast_root = repo_root.join("verifier/w3c_wast/core");
    let mut files = Vec::new();
    collect_wast_files(&wast_root, &mut files);
    assert!(
        files.len() >= 140,
        "Expected >= 140 W3C Core 2.0 .wast files in {}, found {}",
        wast_root.display(),
        files.len()
    );

    let cfg = Config {
        default_fuel_limit: WAST_CALL_FUEL,
        max_memory_pages: 65536,
        wasm_floats_enabled: true,
        exec_mode: ExecMode::VerifiedJit,
        ship_of_theseus_stubs: false,
    };
    let eng = Engine::new(cfg).expect("engine");

    let mut total_directives = 0usize;
    let mut total_modules = 0usize;
    let mut total_assert_return = 0usize;
    let mut total_assert_trap = 0usize;
    let mut total_assert_exhaustion = 0usize;
    let mut total_assert_unlinkable = 0usize;
    let mut total_assert_invalid = 0usize;
    let mut total_assert_malformed = 0usize;
    let mut failed_files = Vec::new();
    let mut all_failures = Vec::new();

    for path in &files {
        let rel = path.strip_prefix(&wast_root).unwrap_or(path).display().to_string();
        let st = run_one_wast(path, &eng);
        total_directives += st.directives;
        total_modules += st.modules;
        total_assert_return += st.assert_return;
        total_assert_trap += st.assert_trap;
        total_assert_exhaustion += st.assert_exhaustion;
        total_assert_unlinkable += st.assert_unlinkable;
        total_assert_invalid += st.assert_invalid;
        total_assert_malformed += st.assert_malformed;
        if !st.failures.is_empty() {
            println!("  [FAIL] {rel}: {} failure(s) (first: {})", st.failures.len(), st.failures[0]);
            failed_files.push((rel, st.failures.len()));
            for f in st.failures {
                if all_failures.len() < 120 {
                    all_failures.push(f);
                }
            }
        }
    }

    let total_assertions = total_assert_return
        + total_assert_trap
        + total_assert_exhaustion
        + total_assert_unlinkable
        + total_assert_invalid
        + total_assert_malformed;

    println!(
        "\n[W3C Core 2.0 .wast Summary] files={}/{} passed, directives={}, modules={}, total_assertions={} (return={}, trap={}, exhaustion={}, unlinkable={}, invalid={}, malformed={})",
        files.len() - failed_files.len(),
        files.len(),
        total_directives,
        total_modules,
        total_assertions,
        total_assert_return,
        total_assert_trap,
        total_assert_exhaustion,
        total_assert_unlinkable,
        total_assert_invalid,
        total_assert_malformed,
    );

    if !all_failures.is_empty() {
        println!("\n--- Sample Failures (up to 120) ---");
        for f in &all_failures {
            println!("  {f}");
        }
        panic!(
            "{} / {} W3C Core 2.0 .wast files had conformance failures",
            failed_files.len(),
            files.len()
        );
    }
}
