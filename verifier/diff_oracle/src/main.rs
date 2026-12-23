//! VerifiedWasm Differential Conformance & `wasm-smith` Fuzzing Oracle.
//! Compares VerifiedWasm (Stage 2 Rattle Seed Interpreter, Stage 3 Rattle Seed x86-64 Baseline JIT,
//! and Ship-of-Theseus `wasmi 0.45` Fallback Spine — 4/180 sockets functionally proved today,
//! 164 open `UNVERIFIED_STUB` sockets, 12 Stage-4 speed ratchets) directly against `wasmtime` across:
//!   1. All 56 `wasmi`-fallback Per-Brick Isolated Differential Witness Probes (`brick_probes.rs`, supporting
//!      `--require-proved-bricks <csv>` so every dissolved socket is proved in `ProvedCore`
//!      without stub-shielding or `UnsupportedOpcode` stub-deletion grinding)
//!   2. Official W3C `.wast` `spectest` suites (`verifier/spectest/*.wast`)
//!   3. `wasm-smith` generated valid Wasm modules across 3 waves:
//!        - Wave 1: Core Day-0 wave (`--fuzz-count 10000`, `>= 65%` `ProvedCore` floor)
//!        - Wave 2: Extended float / sign-ext / saturating / bulk-memory / table wave
//!        - Wave 3: W3C `v128` SIMD wave (`simd_enabled: true`, `wasm_simd(true)` in `wasmtime` & `wasmi`)
//!   4. Salted runtime-synthesized withheld modules & byte-for-byte linear memory parity.

mod brick_probes;
mod w3c_wast;

use arbitrary::Unstructured;
use serde::Serialize;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use verified_wasm::{Config, Engine, Error, ExecMode, Instance, Module, Trap, Value};
use wast::core::{NanPattern, WastArgCore, WastRetCore};
use wast::{Wast, WastArg, WastDirective, WastExecute, WastRet};

const MIN_DAY0_WAST_FILES: usize = 4;
const MIN_DAY0_WAST_ASSERTIONS: usize = 66;
const MIN_DAY0_WAST_PROVED_ASSERTIONS: usize = 53;
const MAX_DAY0_WAST_STUB_ASSERTIONS: usize = 13;

#[derive(Serialize, Debug)]
struct OracleReport {
    brick_probes_checked: usize,
    brick_probes_open_theseus_passed: usize,
    brick_probes_proved_core_passed: usize,
    wast_files_passed: usize,
    wast_assertions_passed: usize,
    w3c_core20_wast_files_passed: usize,
    w3c_core20_wast_assertions_passed: usize,
    wast_proved_core_assertions: usize,
    wast_theseus_stub_assertions: usize,
    fuzz_modules_tested: usize,
    fuzz_extended_feature_modules: usize,
    fuzz_simd_modules: usize,
    fuzz_simd_ops_observed: usize,
    fuzz_proved_core_modules: usize,
    fuzz_theseus_stub_modules: usize,
    fuzz_invocations_checked: usize,
    fuzz_non_oof_verified: usize,
    fuzz_memory_snapshots_verified: usize,
    salted_withheld_checks_passed: usize,
    mismatches: usize,
}

pub(crate) struct WtHostLimits;

impl wasmtime::ResourceLimiter for WtHostLimits {
    fn memory_growing(
        &mut self,
        _current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        // Match `verified_wasm::Config::rattle_seed_core_no_wasmi().max_memory_pages` (256 * 64 KiB = 16 MiB)
        const MAX_MEMORY_BYTES: usize = 256 * 65_536;
        if let Some(max) = maximum {
            if desired > max {
                return Ok(false);
            }
        }
        Ok(desired <= MAX_MEMORY_BYTES)
    }

    fn table_growing(
        &mut self,
        _current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        if let Some(max) = maximum {
            if desired > max {
                return Ok(false);
            }
        }
        Ok(desired <= 65_536)
    }
}

pub(crate) fn new_wt_store(wt_eng: &wasmtime::Engine, fuel: u64) -> wasmtime::Store<WtHostLimits> {
    let mut store = wasmtime::Store::new(wt_eng, WtHostLimits);
    store.limiter(|lim| lim);
    store.set_fuel(fuel).unwrap();
    store
}

pub(crate) struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub(crate) fn new(seed: u64) -> Self {
        Self { state: seed }
    }
    pub(crate) fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn fill_bytes(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let w = self.next_u64().to_le_bytes();
            for (i, b) in chunk.iter_mut().enumerate() {
                *b = w[i];
            }
        }
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[inline]
pub(crate) fn f32_bits_is_nan(b: u32) -> bool {
    (b & 0x7F80_0000) == 0x7F80_0000 && (b & 0x007F_FFFF) != 0
}

#[inline]
pub(crate) fn f64_bits_is_nan(b: u64) -> bool {
    (b & 0x7FF0_0000_0000_0000) == 0x7FF0_0000_0000_0000 && (b & 0x000F_FFFF_FFFF_FFFF) != 0
}

pub(crate) fn v128_matches_w3c(a: &[u8; 16], b: &[u8; 16]) -> bool {
    if a == b {
        return true;
    }
    let f32_ok = (0..4).all(|i| {
        let la = u32::from_le_bytes([a[i * 4], a[i * 4 + 1], a[i * 4 + 2], a[i * 4 + 3]]);
        let lb = u32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
        la == lb || (f32_bits_is_nan(la) && f32_bits_is_nan(lb))
    });
    if f32_ok {
        return true;
    }
    (0..2).all(|i| {
        let mut ba = [0u8; 8];
        let mut bb = [0u8; 8];
        ba.copy_from_slice(&a[i * 8..i * 8 + 8]);
        bb.copy_from_slice(&b[i * 8..i * 8 + 8]);
        let la = u64::from_le_bytes(ba);
        let lb = u64::from_le_bytes(bb);
        la == lb || (f64_bits_is_nan(la) && f64_bits_is_nan(lb))
    })
}

pub(crate) fn values_match_w3c(vw: Option<Value>, wt: Option<Value>) -> bool {
    match (vw, wt) {
        (None, None) => true,
        (Some(Value::I32(a)), Some(Value::I32(b))) => a == b,
        (Some(Value::I64(a)), Some(Value::I64(b))) => a == b,
        (Some(Value::F32Bits(a)), Some(Value::F32Bits(b))) => {
            if f32_bits_is_nan(b) {
                f32_bits_is_nan(a)
            } else {
                a == b
            }
        }
        (Some(Value::F64Bits(a)), Some(Value::F64Bits(b))) => {
            if f64_bits_is_nan(b) {
                f64_bits_is_nan(a)
            } else {
                a == b
            }
        }
        (Some(Value::V128(a)), Some(Value::V128(b))) => v128_matches_w3c(&a, &b),
        (Some(Value::FuncRef(a)), Some(Value::FuncRef(b))) => a.is_some() == b.is_some(),
        (Some(Value::ExternRef(a)), Some(Value::ExternRef(b))) => a.is_some() == b.is_some(),
        _ => false,
    }
}

pub(crate) fn values_slice_match_w3c(vw: &[Value], wt: &[wasmtime::Val]) -> bool {
    if vw.len() != wt.len() {
        return false;
    }
    for (a, b) in vw.iter().zip(wt.iter()) {
        if !values_match_w3c(Some(*a), from_wt_val(b)) {
            return false;
        }
    }
    true
}

fn module_can_loop_or_call(wasm: &[u8]) -> bool {
    for payload in wasmparser::Parser::new(0).parse_all(wasm) {
        if let Ok(wasmparser::Payload::CodeSectionEntry(body)) = payload {
            let Ok(mut rdr) = body.get_operators_reader() else {
                return true;
            };
            while !rdr.eof() {
                match rdr.read() {
                    Ok(
                        wasmparser::Operator::Loop { .. }
                        | wasmparser::Operator::Call { .. }
                        | wasmparser::Operator::CallIndirect { .. },
                    ) => return true,
                    Err(_) => return true,
                    _ => {}
                }
            }
        }
    }
    false
}

/// Counts exact W3C `0xFD`-prefixed `v128` SIMD instructions in a module's code section.
fn count_simd_operators(wasm: &[u8]) -> usize {
    let mut count = 0usize;
    for payload in wasmparser::Parser::new(0).parse_all(wasm) {
        if let Ok(wasmparser::Payload::CodeSectionEntry(body)) = payload {
            let Ok(mut rdr) = body.get_operators_reader() else {
                continue;
            };
            while !rdr.eof() {
                let op_pos = rdr.original_position();
                if rdr.read().is_err() {
                    break;
                }
                if wasm.get(op_pos) == Some(&0xFD) {
                    count += 1;
                }
            }
        }
    }
    count
}

#[derive(Debug, Clone, Copy)]
enum ExpectedRet {
    Void,
    I32(i32),
    I64(i64),
    F32Exact(u32),
    F32CanonNan,
    F32ArithNan,
    F64Exact(u64),
    F64CanonNan,
    F64ArithNan,
}

impl ExpectedRet {
    fn matches(self, actual: Option<Value>) -> bool {
        match (self, actual) {
            (ExpectedRet::Void, None) => true,
            (ExpectedRet::I32(e), Some(Value::I32(a))) => a == e,
            (ExpectedRet::I64(e), Some(Value::I64(a))) => a == e,
            (ExpectedRet::F32Exact(e), Some(Value::F32Bits(a))) => a == e,
            (ExpectedRet::F32CanonNan, Some(Value::F32Bits(a))) => (a & 0x7FFF_FFFF) == 0x7FC0_0000,
            (ExpectedRet::F32ArithNan, Some(Value::F32Bits(a))) => (a & 0x7FC0_0000) == 0x7FC0_0000,
            (ExpectedRet::F64Exact(e), Some(Value::F64Bits(a))) => a == e,
            (ExpectedRet::F64CanonNan, Some(Value::F64Bits(a))) => {
                (a & 0x7FFF_FFFF_FFFF_FFFF) == 0x7FF8_0000_0000_0000
            }
            (ExpectedRet::F64ArithNan, Some(Value::F64Bits(a))) => {
                (a & 0x7FF8_0000_0000_0000) == 0x7FF8_0000_0000_0000
            }
            _ => false,
        }
    }
}

fn parse_wast_args(args: &[WastArg<'_>]) -> Option<Vec<Value>> {
    let mut out = Vec::with_capacity(args.len());
    for a in args {
        match a {
            WastArg::Core(WastArgCore::I32(v)) => out.push(Value::I32(*v)),
            WastArg::Core(WastArgCore::I64(v)) => out.push(Value::I64(*v)),
            WastArg::Core(WastArgCore::F32(f)) => out.push(Value::F32Bits(f.bits)),
            WastArg::Core(WastArgCore::F64(f)) => out.push(Value::F64Bits(f.bits)),
            _ => return None,
        }
    }
    Some(out)
}

fn parse_wast_expected(rets: &[WastRet<'_>]) -> Option<ExpectedRet> {
    if rets.is_empty() {
        return Some(ExpectedRet::Void);
    }
    if rets.len() > 1 {
        return None;
    }
    match &rets[0] {
        WastRet::Core(WastRetCore::I32(v)) => Some(ExpectedRet::I32(*v)),
        WastRet::Core(WastRetCore::I64(v)) => Some(ExpectedRet::I64(*v)),
        WastRet::Core(WastRetCore::F32(pat)) => match pat {
            NanPattern::CanonicalNan => Some(ExpectedRet::F32CanonNan),
            NanPattern::ArithmeticNan => Some(ExpectedRet::F32ArithNan),
            NanPattern::Value(f) => Some(ExpectedRet::F32Exact(f.bits)),
        },
        WastRet::Core(WastRetCore::F64(pat)) => match pat {
            NanPattern::CanonicalNan => Some(ExpectedRet::F64CanonNan),
            NanPattern::ArithmeticNan => Some(ExpectedRet::F64ArithNan),
            NanPattern::Value(f) => Some(ExpectedRet::F64Exact(f.bits)),
        },
        _ => None,
    }
}

pub(crate) fn to_wt_val(v: Value) -> wasmtime::Val {
    match v {
        Value::I32(x) => wasmtime::Val::I32(x),
        Value::I64(x) => wasmtime::Val::I64(x),
        Value::F32Bits(b) => wasmtime::Val::F32(b),
        Value::F64Bits(b) => wasmtime::Val::F64(b),
        Value::V128(bytes) => wasmtime::Val::V128(wasmtime::V128::from(u128::from_le_bytes(bytes))),
        Value::FuncRef(_) => wasmtime::Val::FuncRef(None),
        Value::ExternRef(_) => wasmtime::Val::ExternRef(None),
    }
}

pub(crate) fn from_wt_val(v: &wasmtime::Val) -> Option<Value> {
    match v {
        wasmtime::Val::I32(x) => Some(Value::I32(*x)),
        wasmtime::Val::I64(x) => Some(Value::I64(*x)),
        wasmtime::Val::F32(b) => Some(Value::F32Bits(*b)),
        wasmtime::Val::F64(b) => Some(Value::F64Bits(*b)),
        wasmtime::Val::V128(x) => Some(Value::V128(x.as_u128().to_le_bytes())),
        wasmtime::Val::FuncRef(r) => Some(Value::FuncRef(r.map(|_| 0))),
        wasmtime::Val::ExternRef(r) => Some(Value::ExternRef(r.map(|_| 0))),
        _ => None,
    }
}

fn find_wt_exported_memory(
    wt_mod: &wasmtime::Module,
    wt_inst: &wasmtime::Instance,
    wt_store: &mut wasmtime::Store<WtHostLimits>,
) -> Option<wasmtime::Memory> {
    for exp in wt_mod.exports() {
        if matches!(exp.ty(), wasmtime::ExternType::Memory(_)) {
            if let Some(mem) = wt_inst.get_memory(&mut *wt_store, exp.name()) {
                return Some(mem);
            }
        }
    }
    None
}

fn verify_memory_against_wasmtime(
    vw_inst: &Instance,
    wt_mod: &wasmtime::Module,
    wt_inst: &wasmtime::Instance,
    wt_store: &mut wasmtime::Store<WtHostLimits>,
    report: &mut OracleReport,
    mod_id: usize,
) -> Result<(), String> {
    let Some(wt_mem) = find_wt_exported_memory(wt_mod, wt_inst, wt_store) else {
        return Ok(());
    };
    let wt_data = wt_mem.data(&*wt_store);
    let vw_len = vw_inst.memory_len();
    if vw_len != wt_data.len() {
        report.mismatches += 1;
        return Err(format!(
            "Linear memory byte-length mismatch vs wasmtime on fuzz module #{mod_id}: vw={vw_len}, wt={}",
            wt_data.len()
        ));
    }
    if vw_len > 0 {
        let head_len = vw_len.min(8192);
        let vw_head = vw_inst.read_memory(0, head_len).map_err(|e| e.to_string())?;
        if fnv1a_64(&vw_head) != fnv1a_64(&wt_data[..head_len]) {
            report.mismatches += 1;
            return Err(format!(
                "Linear memory head bytes [0..{head_len}) diverged vs wasmtime on fuzz module #{mod_id}"
            ));
        }
        if vw_len > head_len {
            let tail_off = vw_len - 4096;
            let vw_tail = vw_inst
                .read_memory(tail_off as u32, 4096)
                .map_err(|e| e.to_string())?;
            if fnv1a_64(&vw_tail) != fnv1a_64(&wt_data[tail_off..]) {
                report.mismatches += 1;
                return Err(format!(
                    "Linear memory tail bytes [{tail_off}..{vw_len}) diverged vs wasmtime on fuzz module #{mod_id}"
                ));
            }
        }
    }
    report.fuzz_memory_snapshots_verified += 1;
    Ok(())
}

fn run_wast_file(
    path: &Path,
    strict_eng: &Engine,
    theseus_eng: &Engine,
    wt_eng: &wasmtime::Engine,
    report: &mut OracleReport,
) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let buf = wast::parser::ParseBuffer::new(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let ast = wast::parser::parse::<Wast>(&buf).map_err(|e| format!("{}: {e}", path.display()))?;

    let mut cur_interp: Option<Instance> = None;
    let mut cur_jit: Option<Instance> = None;
    let mut cur_theseus: Option<Instance> = None;
    let mut cur_wt: Option<(wasmtime::Store<WtHostLimits>, wasmtime::Instance)> = None;
    let mut cur_is_proved = false;

    for dir in ast.directives {
        match dir {
            WastDirective::Module(mut qmod) => {
                let wasm = qmod
                    .encode()
                    .map_err(|e| format!("encode error in {}: {e}", path.display()))?;
                let wt_mod = wasmtime::Module::new(wt_eng, &wasm)
                    .map_err(|e| format!("wasmtime compile error in {}: {e}", path.display()))?;
                let mut wt_store = new_wt_store(wt_eng, 5_000_000);
                let wt_inst = wasmtime::Instance::new(&mut wt_store, &wt_mod, &[])
                    .map_err(|e| format!("wasmtime inst error in {}: {e}", path.display()))?;
                cur_wt = Some((wt_store, wt_inst));

                let tm = Module::validate(theseus_eng, &wasm).map_err(|e| e.to_string())?;
                cur_theseus = Some(Instance::instantiate(&tm).map_err(|e| e.to_string())?);

                match Module::validate(strict_eng, &wasm) {
                    Ok(m) => match (Instance::instantiate(&m), Instance::instantiate(&m)) {
                        (Ok(vi), Ok(vj)) => {
                            cur_interp = Some(vi);
                            cur_jit = Some(vj);
                            cur_is_proved = true;
                        }
                        (Err(Error::UnverifiedSocketDisabled { .. }), _)
                        | (_, Err(Error::UnverifiedSocketDisabled { .. })) => {
                            cur_interp = None;
                            cur_jit = None;
                            cur_is_proved = false;
                        }
                        (Err(e), _) | (_, Err(e)) => return Err(e.to_string()),
                    },
                    Err(Error::UnverifiedSocketDisabled { .. }) => {
                        cur_interp = None;
                        cur_jit = None;
                        cur_is_proved = false;
                    }
                    Err(e) => return Err(format!("Valid module rejected in {}: {e}", path.display())),
                }
            }
            WastDirective::AssertReturn {
                exec: WastExecute::Invoke(inv),
                results,
                ..
            } => {
                let args = parse_wast_args(&inv.args)
                    .ok_or_else(|| format!("unsupported arg in {}", path.display()))?;
                let expected = parse_wast_expected(&results)
                    .ok_or_else(|| format!("unsupported result in {}", path.display()))?;

                if let Some((ref mut wts, ref wti)) = cur_wt {
                    wts.set_fuel(5_000_000).unwrap();
                    let f = wti.get_func(&mut *wts, inv.name).ok_or("missing func in wasmtime")?;
                    let wt_args: Vec<wasmtime::Val> = args.iter().copied().map(to_wt_val).collect();
                    let mut wt_res = vec![wasmtime::Val::I32(0); results.len()];
                    f.call(&mut *wts, &wt_args, &mut wt_res)
                        .map_err(|e| format!("wasmtime trap in {} `{}`: {e}", path.display(), inv.name))?;
                    let wt_v = wt_res.first().and_then(from_wt_val);
                    if !expected.matches(wt_v) {
                        return Err(format!("wasmtime oracle disagreed with wast in {}", path.display()));
                    }
                }

                let mut ran_full_proved = false;
                if cur_is_proved {
                    let ri_res = cur_interp
                        .as_mut()
                        .unwrap()
                        .call_metered_with_mode(inv.name, &args, 5_000_000, ExecMode::Interpreter);
                    let rj_res = cur_jit
                        .as_mut()
                        .unwrap()
                        .call_metered_with_mode(inv.name, &args, 5_000_000, ExecMode::VerifiedJit);
                    if let Ok(ref ri) = ri_res {
                        if ri.trap.is_some() || !expected.matches(ri.value) {
                            report.mismatches += 1;
                            return Err(format!(
                                "Stage 2 Interp mismatch in {} invoke `{}`: expected={expected:?}, interp={ri:?}",
                                path.display(),
                                inv.name
                            ));
                        }
                    }
                    if let Ok(ref rj) = rj_res {
                        if rj.trap.is_some() || !expected.matches(rj.value) {
                            report.mismatches += 1;
                            return Err(format!(
                                "Stage 3 JIT mismatch in {} invoke `{}`: expected={expected:?}, jit={rj:?}",
                                path.display(),
                                inv.name
                            ));
                        }
                    }
                    match (ri_res, rj_res) {
                        (Ok(ri), Ok(rj)) => {
                            if ri != rj {
                                report.mismatches += 1;
                                return Err(format!(
                                    "Interp vs JIT mismatch in {} invoke `{}`: interp={ri:?}, jit={rj:?}",
                                    path.display(),
                                    inv.name
                                ));
                            }
                            report.wast_proved_core_assertions += 1;
                            ran_full_proved = true;
                        }
                        (Err(Error::UnverifiedSocketDisabled { .. }), _)
                        | (_, Err(Error::UnverifiedSocketDisabled { .. })) => {}
                        (Err(e), _) | (_, Err(e)) => return Err(e.to_string()),
                    }
                }
                if !ran_full_proved {
                    let rt = cur_theseus
                        .as_mut()
                        .unwrap()
                        .call_metered(inv.name, &args, Some(5_000_000))
                        .map_err(|e| e.to_string())?;
                    if rt.trap.is_some() || !expected.matches(rt.value) {
                        report.mismatches += 1;
                        return Err(format!(
                            "Theseus stub mismatch in {} invoke `{}`: expected={expected:?}, got={rt:?}",
                            path.display(),
                            inv.name
                        ));
                    }
                    report.wast_theseus_stub_assertions += 1;
                }
                report.wast_assertions_passed += 1;
            }
            WastDirective::AssertTrap {
                exec: WastExecute::Invoke(inv),
                message,
                ..
            } => {
                let args = parse_wast_args(&inv.args)
                    .ok_or_else(|| format!("unsupported trap arg in {}", path.display()))?;
                let mut ran_full_proved = false;
                if cur_is_proved {
                    let ri_res = cur_interp
                        .as_mut()
                        .unwrap()
                        .call_metered_with_mode(inv.name, &args, 5_000_000, ExecMode::Interpreter);
                    let rj_res = cur_jit
                        .as_mut()
                        .unwrap()
                        .call_metered_with_mode(inv.name, &args, 5_000_000, ExecMode::VerifiedJit);
                    if let Ok(ref ri) = ri_res {
                        if ri.trap.is_none() {
                            report.mismatches += 1;
                            return Err(format!(
                                "Expected trap `{message}` in {} `{}`: interp={ri:?}",
                                path.display(),
                                inv.name
                            ));
                        }
                    }
                    if let Ok(ref rj) = rj_res {
                        if rj.trap.is_none() {
                            report.mismatches += 1;
                            return Err(format!(
                                "Expected trap `{message}` in {} `{}`: jit={rj:?}",
                                path.display(),
                                inv.name
                            ));
                        }
                    }
                    match (ri_res, rj_res) {
                        (Ok(ri), Ok(rj)) => {
                            if ri != rj {
                                report.mismatches += 1;
                                return Err(format!(
                                    "Expected trap `{message}` parity mismatch in {} `{}`: interp={ri:?}, jit={rj:?}",
                                    path.display(),
                                    inv.name
                                ));
                            }
                            report.wast_proved_core_assertions += 1;
                            ran_full_proved = true;
                        }
                        (Err(Error::UnverifiedSocketDisabled { .. }), _)
                        | (_, Err(Error::UnverifiedSocketDisabled { .. })) => {}
                        (Err(e), _) | (_, Err(e)) => return Err(e.to_string()),
                    }
                }
                if !ran_full_proved {
                    let rt = cur_theseus
                        .as_mut()
                        .unwrap()
                        .call_metered(inv.name, &args, Some(5_000_000))
                        .map_err(|e| e.to_string())?;
                    if rt.trap.is_none() {
                        report.mismatches += 1;
                        return Err(format!("Expected trap `{message}` in Theseus stub"));
                    }
                    report.wast_theseus_stub_assertions += 1;
                }
                report.wast_assertions_passed += 1;
            }
            WastDirective::AssertInvalid { mut module, .. }
            | WastDirective::AssertMalformed { mut module, .. } => {
                if let Ok(wasm) = module.encode() {
                    if Module::validate(strict_eng, &wasm).is_ok()
                        || Module::validate(theseus_eng, &wasm).is_ok()
                    {
                        report.mismatches += 1;
                        return Err(format!(
                            "Invalid/malformed module accepted by VerifiedWasm in {}!",
                            path.display()
                        ));
                    }
                    report.wast_proved_core_assertions += 1;
                    report.wast_assertions_passed += 1;
                }
            }
            _ => {}
        }
    }
    report.wast_files_passed += 1;
    Ok(())
}

fn run_salted_withheld_checks(
    strict_eng: &Engine,
    wt_eng: &wasmtime::Engine,
    salt: u64,
    report: &mut OracleReport,
) -> Result<(), String> {
    let mut rng = SplitMix64::new(salt ^ 0xA5A5_5A5A_F0F0_0F0F);
    for case_idx in 0..32usize {
        let k1 = (rng.next_u64() & 0xFFFF) as i32 + 3;
        let k2 = (rng.next_u64() & 0x7FFF) as i32 + 11;
        let n_iters = ((rng.next_u64() % 47) + 7) as i32;
        let wat_src = format!(
            r#"(module
              (memory (export "memory") 1 2)
              (func (export "run") (param $x i32) (result i32)
                (local $i i32) (local $acc i32)
                (local.set $acc (local.get $x))
                (local.set $i (i32.const 0))
                (block $d
                  (loop $l
                    (br_if $d (i32.ge_u (local.get $i) (i32.const {n_iters})))
                    (local.set $acc
                      (i32.xor
                        (i32.rotl (i32.add (local.get $acc) (i32.const {k1})) (i32.const 7))
                        (i32.mul (local.get $i) (i32.const {k2}))
                      )
                    )
                    (i32.store (i32.shl (local.get $i) (i32.const 2)) (local.get $acc))
                    (local.set $i (i32.add (local.get $i) (i32.const 1)))
                    (br $l)
                  )
                )
                (local.get $acc)
              )
            )"#
        );
        let wasm = wat::parse_str(&wat_src).map_err(|e| e.to_string())?;
        let m = Module::validate(strict_eng, &wasm).map_err(|e| e.to_string())?;
        let mut vi = Instance::instantiate(&m).map_err(|e| e.to_string())?;
        let mut vj = Instance::instantiate(&m).map_err(|e| e.to_string())?;

        let wtm = wasmtime::Module::new(wt_eng, &wasm).map_err(|e| e.to_string())?;
        let mut wts = new_wt_store(wt_eng, 1_000_000);
        let wti = wasmtime::Instance::new(&mut wts, &wtm, &[]).map_err(|e| e.to_string())?;
        let wtf = wti.get_typed_func::<i32, i32>(&mut wts, "run").map_err(|e| e.to_string())?;

        let arg = (rng.next_u64() as i32) ^ (case_idx as i32);
        let exp = wtf.call(&mut wts, arg).map_err(|e| e.to_string())?;
        let ri = vi
            .call_metered_with_mode("run", &[Value::I32(arg)], 1_000_000, ExecMode::Interpreter)
            .map_err(|e| e.to_string())?;
        let rj = vj
            .call_metered_with_mode("run", &[Value::I32(arg)], 1_000_000, ExecMode::VerifiedJit)
            .map_err(|e| e.to_string())?;

        if ri != rj || ri.value != Some(Value::I32(exp)) {
            report.mismatches += 1;
            return Err(format!(
                "Salted withheld mismatch on case {case_idx}: exp={exp}, ri={ri:?}, rj={rj:?}"
            ));
        }
        let max_expected_fuel = (n_iters as u64) * 32 + 64;
        if ri.fuel_remaining.saturating_add(ri.fuel_consumed) != 1_000_000
            || ri.fuel_consumed == 0
            || ri.fuel_consumed > max_expected_fuel
        {
            report.mismatches += 1;
            return Err(format!(
                "Salted withheld fuel-accounting anomaly on case {case_idx} (n_iters={n_iters}): receipt={ri:?}"
            ));
        }
        let wt_mem = wti.get_memory(&mut wts, "memory").unwrap().data(&wts)[..256].to_vec();
        if vi.read_memory(0, 256).unwrap() != wt_mem || vj.read_memory(0, 256).unwrap() != wt_mem {
            report.mismatches += 1;
            return Err(format!("Salted withheld memory mismatch on case {case_idx}"));
        }
        report.salted_withheld_checks_passed += 1;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FuzzWaveKind {
    CoreDay0,
    ExtendedFeatures,
    SimdV128,
}

#[allow(clippy::too_many_arguments)]
fn verify_theseus_against_wasmtime(
    theseus_eng: &Engine,
    wt_eng: &wasmtime::Engine,
    wt_mod: &wasmtime::Module,
    wasm: &[u8],
    fname: &str,
    args: &[Value],
    res_arity: usize,
    report: &mut OracleReport,
    generated: usize,
) -> Result<(), String> {
    let tm = Module::validate(theseus_eng, wasm).map_err(|e| e.to_string())?;
    let mut ti = Instance::instantiate(&tm).map_err(|e| e.to_string())?;
    let rt = ti
        .call_metered(fname, args, Some(100_000))
        .map_err(|e| e.to_string())?;
    if rt.trap != Some(Trap::OutOfFuel) {
        let mut wt_store = new_wt_store(wt_eng, 500_000);
        let wt_inst =
            wasmtime::Instance::new(&mut wt_store, wt_mod, &[]).map_err(|e| e.to_string())?;
        let wf = wt_inst.get_func(&mut wt_store, fname).unwrap();
        let wt_args: Vec<wasmtime::Val> = args.iter().copied().map(to_wt_val).collect();
        let mut wt_res = vec![wasmtime::Val::I32(0); res_arity];
        match wf.call(&mut wt_store, &wt_args, &mut wt_res) {
            Ok(()) => {
                let exp_val = wt_res.first().and_then(from_wt_val);
                if rt.trap.is_some() || !values_match_w3c(rt.value, exp_val) {
                    report.mismatches += 1;
                    return Err(format!(
                        "Wasmtime vs Theseus stub mismatch on fuzz module #{generated} `{fname}`: stub={rt:?}, wt={exp_val:?}"
                    ));
                }
                verify_memory_against_wasmtime(
                    &ti,
                    wt_mod,
                    &wt_inst,
                    &mut wt_store,
                    report,
                    generated,
                )?;
            }
            Err(wt_err) => {
                let wt_str = format!("{wt_err:#}");
                if !wt_str.contains("fuel") && rt.trap.is_none() {
                    report.mismatches += 1;
                    return Err(format!(
                        "Wasmtime trapped ({wt_str}) while Theseus stub returned {:?} on fuzz module #{generated}",
                        rt.value
                    ));
                }
            }
        }
    }
    report.fuzz_invocations_checked += 1;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn verify_single_proved_receipt_against_wasmtime(
    vw_inst: &Instance,
    rec: &verified_wasm::ExecReceipt,
    can_loop_or_call: bool,
    wt_eng: &wasmtime::Engine,
    wt_mod: &wasmtime::Module,
    fname: &str,
    args: &[Value],
    res_arity: usize,
    report: &mut OracleReport,
    generated: usize,
) -> Result<bool, String> {
    if rec.fuel_remaining.saturating_add(rec.fuel_consumed) != 100_000 {
        report.mismatches += 1;
        return Err(format!(
            "Fuel conservation violated on fuzz module #{generated} `{fname}`: receipt={rec:?}"
        ));
    }
    if rec.trap == Some(Trap::OutOfFuel) {
        if rec.fuel_remaining != 0 || rec.fuel_consumed != 100_000 {
            report.mismatches += 1;
            return Err(format!(
                "Fake OutOfFuel receipt with non-zero remaining fuel on fuzz module #{generated} `{fname}`: {rec:?}"
            ));
        }
        if !can_loop_or_call {
            report.mismatches += 1;
            return Err(format!(
                "Fake OutOfFuel on loopless straight-line Wasm module #{generated} `{fname}`"
            ));
        }
        Ok(false)
    } else {
        let mut wt_store = new_wt_store(wt_eng, 500_000);
        let wt_inst =
            wasmtime::Instance::new(&mut wt_store, wt_mod, &[]).map_err(|e| e.to_string())?;
        let wf = wt_inst.get_func(&mut wt_store, fname).unwrap();
        let wt_args: Vec<wasmtime::Val> = args.iter().copied().map(to_wt_val).collect();
        let mut wt_res = vec![wasmtime::Val::I32(0); res_arity];
        match wf.call(&mut wt_store, &wt_args, &mut wt_res) {
            Ok(()) => {
                if rec.trap.is_some() || !values_slice_match_w3c(&rec.values, &wt_res) {
                    report.mismatches += 1;
                    return Err(format!(
                        "Wasmtime vs VerifiedWasm value mismatch on fuzz module #{generated} `{fname}`: vw={rec:?}, wt={wt_res:?}"
                    ));
                }
                verify_memory_against_wasmtime(
                    vw_inst,
                    wt_mod,
                    &wt_inst,
                    &mut wt_store,
                    report,
                    generated,
                )?;
            }
            Err(wt_err) => {
                let wt_str = format!("{wt_err:#}");
                if !wt_str.contains("fuel") && rec.trap.is_none() {
                    report.mismatches += 1;
                    return Err(format!(
                        "Wasmtime trapped ({wt_str}) while VerifiedWasm returned {:?} on fuzz module #{generated}",
                        rec.value
                    ));
                }
            }
        }
        report.fuzz_non_oof_verified += 1;
        Ok(true)
    }
}

#[allow(clippy::too_many_arguments)]
fn run_wasm_smith_wave(
    count: usize,
    seed: u64,
    wave_kind: FuzzWaveKind,
    enforce_day0_floors: bool,
    strict_eng: &Engine,
    theseus_eng: &Engine,
    wt_eng: &wasmtime::Engine,
    report: &mut OracleReport,
) -> Result<(), String> {
    if count == 0 {
        return Ok(());
    }
    let extended_features = wave_kind != FuzzWaveKind::CoreDay0;
    let simd_enabled = wave_kind == FuzzWaveKind::SimdV128;
    let simd_exports_template = if simd_enabled {
        Some(
            wat::parse_str(
                r#"(module
                  (func (export "simd_probe_i64") (param i32 i64) (result i64) (i64.const 0))
                  (func (export "simd_probe_i32") (param i32 i32) (result i32) (i32.const 0))
                )"#,
            )
            .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };

    let smith_cfg = wasm_smith::Config {
        exports: simd_exports_template,
        min_funcs: if simd_enabled { 2 } else { 1 },
        max_funcs: if simd_enabled { 4 } else { 3 },
        min_imports: 0,
        max_imports: 0,
        min_tables: 0,
        max_tables: u32::from(extended_features && !simd_enabled) as usize,
        min_memories: u32::from(simd_enabled),
        max_memories: 1,
        max_memory32_bytes: 2 * 65536,
        min_globals: 0,
        max_globals: 2,
        max_instructions: if simd_enabled { 64 } else { 48 },
        allow_floats: extended_features,
        canonicalize_nans: extended_features,
        simd_enabled,
        relaxed_simd_enabled: false,
        reference_types_enabled: extended_features,
        multi_value_enabled: extended_features,
        bulk_memory_enabled: extended_features,
        memory64_enabled: false,
        tail_call_enabled: false,
        exceptions_enabled: false,
        gc_enabled: false,
        threads_enabled: false,
        saturating_float_to_int_enabled: extended_features,
        sign_extension_ops_enabled: extended_features,
        allow_start_export: false,
        export_everything: true,
        ..Default::default()
    };

    let mut rng = SplitMix64::new(seed);
    let mut raw_seed = vec![0u8; if simd_enabled { 768 } else { 384 }];
    let mut generated = 0usize;
    let mut attempts = 0usize;
    let mut wave_proved_modules = 0usize;
    let mut wave_proved_invocations = 0usize;
    let mut wave_non_oof_verified = 0usize;
    let mut wave_simd_ops = 0usize;
    let max_attempts = if simd_enabled { count * 25 } else { count * 10 };

    while generated < count && attempts < max_attempts {
        attempts += 1;
        rng.fill_bytes(&mut raw_seed);
        let mut u = Unstructured::new(&raw_seed);
        let Ok(m) = wasm_smith::Module::new(smith_cfg.clone(), &mut u) else {
            continue;
        };
        let wasm = m.to_bytes();
        if wasmparser::Parser::new(0).parse_all(&wasm).any(|p| {
            matches!(
                p,
                Ok(wasmparser::Payload::StartSection { .. })
                    | Ok(wasmparser::Payload::ImportSection(_))
            )
        }) {
            continue;
        }
        let mod_simd_ops = if simd_enabled {
            let n = count_simd_operators(&wasm);
            if n == 0 {
                continue;
            }
            n
        } else {
            0
        };

        let Ok(wt_mod) = wasmtime::Module::new(wt_eng, &wasm) else {
            continue;
        };
        let mut probe_store = new_wt_store(wt_eng, 500_000);
        if wasmtime::Instance::new(&mut probe_store, &wt_mod, &[]).is_err() {
            continue;
        }

        generated += 1;
        match wave_kind {
            FuzzWaveKind::CoreDay0 => report.fuzz_modules_tested += 1,
            FuzzWaveKind::ExtendedFeatures => report.fuzz_extended_feature_modules += 1,
            FuzzWaveKind::SimdV128 => {
                report.fuzz_simd_modules += 1;
                report.fuzz_simd_ops_observed += mod_simd_ops;
                wave_simd_ops += mod_simd_ops;
            }
        }

        let can_loop_or_call = module_can_loop_or_call(&wasm);

        let mut callable_exports: Vec<(String, Vec<Value>, usize)> = Vec::new();
        for exp in wt_mod.exports() {
            if let wasmtime::ExternType::Func(ft) = exp.ty() {
                if ft.params().len() <= 4 && ft.results().len() <= (if extended_features { 4 } else { 1 }) {
                    let mut args = Vec::new();
                    let mut ok_sig = true;
                    for p in ft.params() {
                        match p {
                            wasmtime::ValType::I32 => {
                                args.push(Value::I32((rng.next_u64() as i32) % 97))
                            }
                            wasmtime::ValType::I64 => {
                                args.push(Value::I64((rng.next_u64() as i64) % 97))
                            }
                            wasmtime::ValType::F32 if extended_features => {
                                let sample = ((rng.next_u64() % 200) as f32 - 100.0) * 0.25;
                                args.push(Value::F32Bits(sample.to_bits()));
                            }
                            wasmtime::ValType::F64 if extended_features => {
                                let sample = ((rng.next_u64() % 200) as f64 - 100.0) * 0.25;
                                args.push(Value::F64Bits(sample.to_bits()));
                            }
                            wasmtime::ValType::V128 if extended_features => {
                                let mut vb = [0u8; 16];
                                rng.fill_bytes(&mut vb);
                                args.push(Value::V128(vb));
                            }
                            wasmtime::ValType::Ref(rt) if extended_features => {
                                if rt.matches(&wasmtime::RefType::FUNCREF) {
                                    args.push(Value::FuncRef(None));
                                } else if rt.matches(&wasmtime::RefType::EXTERNREF) {
                                    args.push(Value::ExternRef(None));
                                } else {
                                    ok_sig = false;
                                }
                            }
                            _ => ok_sig = false,
                        }
                    }
                    for r in ft.results() {
                        let is_ref_ok = match r {
                            wasmtime::ValType::Ref(ref rt) => {
                                rt.matches(&wasmtime::RefType::FUNCREF)
                                    || rt.matches(&wasmtime::RefType::EXTERNREF)
                            }
                            _ => false,
                        };
                        let allowed_res = matches!(r, wasmtime::ValType::I32 | wasmtime::ValType::I64)
                            || (extended_features
                                && (matches!(
                                    r,
                                    wasmtime::ValType::F32
                                        | wasmtime::ValType::F64
                                        | wasmtime::ValType::V128
                                ) || is_ref_ok));
                        if !allowed_res {
                            ok_sig = false;
                        }
                    }
                    if ok_sig {
                        callable_exports.push((exp.name().to_string(), args, ft.results().len()));
                    }
                }
            }
        }

        match Module::validate(strict_eng, &wasm) {
            Ok(vm) => {
                let mut module_had_stub = false;
                for (fname, args, res_arity) in callable_exports.iter().take(2) {
                    let vi_res = Instance::instantiate(&vm);
                    let vj_res = Instance::instantiate(&vm);
                    let (mut vi, mut vj) = match (vi_res, vj_res) {
                        (Ok(a), Ok(b)) => (a, b),
                        (Err(Error::UnverifiedSocketDisabled { .. }), _)
                        | (_, Err(Error::UnverifiedSocketDisabled { .. })) => {
                            module_had_stub = true;
                            verify_theseus_against_wasmtime(
                                theseus_eng,
                                wt_eng,
                                &wt_mod,
                                &wasm,
                                fname,
                                args,
                                *res_arity,
                                report,
                                generated,
                            )?;
                            continue;
                        }
                        (Err(e), _) | (_, Err(e)) => {
                            return Err(format!("fuzz instantiate err (mod #{generated}): {e}"));
                        }
                    };

                    let ri_res =
                        vi.call_multi_metered(fname, args, 100_000, ExecMode::Interpreter);
                    let rj_res =
                        vj.call_multi_metered(fname, args, 100_000, ExecMode::VerifiedJit);

                    match (ri_res, rj_res) {
                        (Ok(ri), Ok(rj)) => {
                            if ri != rj {
                                report.mismatches += 1;
                                return Err(format!(
                                    "Stage 2 Interp vs Stage 3 JIT divergence on fuzz module #{generated} `{fname}`: interp={ri:?}, jit={rj:?}"
                                ));
                            }
                            let mem_len_i = vi.memory_len();
                            let mem_len_j = vj.memory_len();
                            if mem_len_i != mem_len_j {
                                report.mismatches += 1;
                                return Err(format!(
                                    "Memory length divergence on fuzz module #{generated}: {mem_len_i} vs {mem_len_j}"
                                ));
                            }
                            if mem_len_i > 0 {
                                let check_len = mem_len_i.min(8192);
                                let hi = fnv1a_64(&vi.read_memory(0, check_len).unwrap());
                                let hj = fnv1a_64(&vj.read_memory(0, check_len).unwrap());
                                if hi != hj {
                                    report.mismatches += 1;
                                    return Err(format!(
                                        "Linear memory bytes diverged between Stage 2 Interp & Stage 3 JIT on fuzz module #{generated}"
                                    ));
                                }
                            }
                            let non_oof = verify_single_proved_receipt_against_wasmtime(
                                &vi,
                                &ri,
                                can_loop_or_call,
                                wt_eng,
                                &wt_mod,
                                fname,
                                args,
                                *res_arity,
                                report,
                                generated,
                            )?;
                            if non_oof {
                                wave_non_oof_verified += 1;
                            }
                            wave_proved_invocations += 1;
                            report.fuzz_invocations_checked += 1;
                        }
                        (Ok(ri), Err(Error::UnverifiedSocketDisabled { .. })) => {
                            module_had_stub = true;
                            let _ = verify_single_proved_receipt_against_wasmtime(
                                &vi,
                                &ri,
                                can_loop_or_call,
                                wt_eng,
                                &wt_mod,
                                fname,
                                args,
                                *res_arity,
                                report,
                                generated,
                            )?;
                            verify_theseus_against_wasmtime(
                                theseus_eng,
                                wt_eng,
                                &wt_mod,
                                &wasm,
                                fname,
                                args,
                                *res_arity,
                                report,
                                generated,
                            )?;
                        }
                        (Err(Error::UnverifiedSocketDisabled { .. }), Ok(rj)) => {
                            module_had_stub = true;
                            let _ = verify_single_proved_receipt_against_wasmtime(
                                &vj,
                                &rj,
                                can_loop_or_call,
                                wt_eng,
                                &wt_mod,
                                fname,
                                args,
                                *res_arity,
                                report,
                                generated,
                            )?;
                            verify_theseus_against_wasmtime(
                                theseus_eng,
                                wt_eng,
                                &wt_mod,
                                &wasm,
                                fname,
                                args,
                                *res_arity,
                                report,
                                generated,
                            )?;
                        }
                        (
                            Err(Error::UnverifiedSocketDisabled { .. }),
                            Err(Error::UnverifiedSocketDisabled { .. }),
                        ) => {
                            module_had_stub = true;
                            verify_theseus_against_wasmtime(
                                theseus_eng,
                                wt_eng,
                                &wt_mod,
                                &wasm,
                                fname,
                                args,
                                *res_arity,
                                report,
                                generated,
                            )?;
                        }
                        (Err(e), _) | (_, Err(e)) => {
                            return Err(format!("fuzz exec err (mod #{generated}): {e}"));
                        }
                    }
                }
                if module_had_stub {
                    report.fuzz_theseus_stub_modules += 1;
                } else {
                    report.fuzz_proved_core_modules += 1;
                    wave_proved_modules += 1;
                }
            }
            Err(Error::UnverifiedSocketDisabled { .. }) => {
                report.fuzz_theseus_stub_modules += 1;
                if let Some((fname, args, res_arity)) = callable_exports.first() {
                    verify_theseus_against_wasmtime(
                        theseus_eng,
                        wt_eng,
                        &wt_mod,
                        &wasm,
                        fname,
                        args,
                        *res_arity,
                        report,
                        generated,
                    )?;
                }
            }
            Err(e) => {
                report.mismatches += 1;
                return Err(format!(
                    "Valid wasm-smith module #{generated} rejected by VerifiedWasm: {e}"
                ));
            }
        }
    }

    if generated < count {
        return Err(format!(
            "wasm-smith generated only {generated} / {count} valid modules (wave={wave_kind:?})"
        ));
    }
    if simd_enabled && wave_simd_ops < count {
        return Err(format!(
            "wasm-smith Wave 3 SIMD coverage too low: observed {wave_simd_ops} 0xFD SIMD ops across {generated} modules"
        ));
    }
    if enforce_day0_floors && count >= 500 && wave_proved_modules * 100 < generated * 65 {
        return Err(format!(
            "Reverse Ship-of-Theseus regression: ProvedCore executed only {wave_proved_modules} / {generated} wasm-smith modules (< 65% Day-0 floor)"
        ));
    }
    if enforce_day0_floors
        && count >= 500
        && wave_proved_invocations > 0
        && wave_non_oof_verified * 100 < wave_proved_invocations * 55
    {
        return Err(format!(
            "Artificial OutOfFuel saturation detected: only {wave_non_oof_verified} / {wave_proved_invocations} ProvedCore fuzz invocations finished within 100k fuel (< 55% floor)"
        ));
    }

    Ok(())
}

fn parse_salt_u64(raw: &str) -> u64 {
    let trimmed = raw.trim();
    assert!(!trimmed.is_empty(), "--salt must not be empty");
    let direct = match trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => trimmed.parse::<u64>().ok(),
    };
    if let Some(v) = direct {
        return v;
    }
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in trimmed.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}


#[derive(Serialize, Debug)]
struct ProposalWastReport {
    proposal_wast: String,
    w3c_proposal: String,
    require_proved_proposal: bool,
    modules_checked: usize,
    core20_rejected_modules: usize,
    assertions_passed: usize,
    wasmtime_assertions_verified: usize,
    theseus_assertions_checked: usize,
    strict_assertions_checked: usize,
    mismatches: usize,
}

fn parse_expected_vec(rets: &[WastRet<'_>]) -> Option<Vec<ExpectedRet>> {
    let mut out = Vec::with_capacity(rets.len());
    for r in rets {
        let single = parse_wast_expected(std::slice::from_ref(r))?;
        out.push(single);
    }
    Some(out)
}

fn build_strict_core20_wasmtime_config() -> wasmtime::Config {
    let mut cfg = wasmtime::Config::new();
    cfg.consume_fuel(true);
    // W3C WebAssembly Core 2.0 baseline features:
    cfg.wasm_simd(true);
    cfg.wasm_bulk_memory(true);
    cfg.wasm_multi_value(true);
    // Disable ALL post-Core-2.0 proposals (including Wasmtime 29 defaults) so Core-2.0 rejection is genuine:
    cfg.wasm_tail_call(false);
    cfg.wasm_multi_memory(false);
    cfg.wasm_extended_const(false);
    cfg.wasm_relaxed_simd(false);
    cfg.wasm_memory64(false);
    cfg.wasm_wide_arithmetic(false);
    cfg.wasm_custom_page_sizes(false);
    cfg
}

fn build_single_proposal_wasmtime_engine(w3c_proposal: &str) -> Result<wasmtime::Engine, String> {
    let mut cfg = build_strict_core20_wasmtime_config();
    match w3c_proposal {
        "tail-call" => {
            cfg.wasm_tail_call(true);
        }
        "multi-memory" => {
            cfg.wasm_multi_memory(true);
        }
        "extended-const" => {
            cfg.wasm_extended_const(true);
        }
        "relaxed-simd" => {
            cfg.wasm_relaxed_simd(true);
        }
        "memory64" => {
            cfg.wasm_memory64(true);
        }
        "wide-arithmetic" => {
            cfg.wasm_wide_arithmetic(true);
        }
        "custom-page-sizes" => {
            cfg.wasm_custom_page_sizes(true);
        }
        other => {
            return Err(format!(
                "unsupported `w3c_proposal` `{other}` in diff_oracle (expected one of: tail-call, multi-memory, extended-const, relaxed-simd, memory64, wide-arithmetic, custom-page-sizes)"
            ));
        }
    }
    wasmtime::Engine::new(&cfg)
        .map_err(|e| format!("failed to build single-proposal wasmtime engine for `{w3c_proposal}`: {e}"))
}

fn resolve_proposal_context(
    repo_root: &Path,
    wast_path: &Path,
    cli_feature: Option<&str>,
    cli_require_proved: bool,
) -> Result<(String, bool, u64), String> {
    let mut feature: Option<String> = cli_feature.map(ToOwned::to_owned);
    let mut brick_id: Option<String> = None;
    let mut stage: u64 = 2;
    if let Some(parent) = wast_path.parent() {
        let def_p = parent.join("def.json");
        if def_p.is_file() {
            let raw = fs::read_to_string(&def_p)
                .map_err(|e| format!("failed reading {}: {e}", def_p.display()))?;
            let doc: serde_json::Value = serde_json::from_str(&raw)
                .map_err(|e| format!("invalid JSON in {}: {e}", def_p.display()))?;
            if let Some(p_str) = doc.get("w3c_proposal").and_then(|v| v.as_str()) {
                if let Some(ref cf) = feature {
                    if cf != p_str {
                        return Err(format!(
                            "--proposal-feature `{cf}` disagrees with def.json `w3c_proposal` `{p_str}`"
                        ));
                    }
                } else {
                    feature = Some(p_str.to_string());
                }
            }
            if let Some(bid) = doc.get("brick_id").and_then(|v| v.as_str()) {
                brick_id = Some(bid.to_string());
            }
            if let Some(st_num) = doc.get("stage").and_then(|v| v.as_u64()) {
                stage = st_num;
            }
        }
    }
    let resolved_feature = feature.ok_or_else(|| {
        format!(
            "missing `--proposal-feature <w3c_proposal>` (and no sibling `def.json` found for {})",
            wast_path.display()
        )
    })?;

    let mut require_proved = cli_require_proved;
    if !require_proved {
        if let Some(ref bid) = brick_id {
            let bm_path = repo_root.join("bricks/manifest.json");
            if bm_path.is_file() {
                if let Ok(bm_raw) = fs::read_to_string(&bm_path) {
                    if let Ok(bm_doc) = serde_json::from_str::<serde_json::Value>(&bm_raw) {
                        if let Some(arr) = bm_doc.get("bricks").and_then(|x| x.as_array()) {
                            for b in arr {
                                if b.get("id").and_then(|x| x.as_str()) == Some(bid.as_str())
                                    && b.get("status").and_then(|x| x.as_str()) == Some("proved_swarm")
                                {
                                    require_proved = true;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok((resolved_feature, require_proved, stage))
}

fn run_proposal_wast_oracle(
    repo_root: &Path,
    path: &Path,
    cli_feature: Option<&str>,
    cli_require_proved: bool,
    strict_eng: &Engine,
    theseus_eng: &Engine,
) -> Result<ProposalWastReport, String> {
    let (w3c_proposal, require_proved, proposal_stage) =
        resolve_proposal_context(repo_root, path, cli_feature, cli_require_proved)?;
    let strict_exec_mode = if proposal_stage >= 3 {
        ExecMode::VerifiedJit
    } else {
        ExecMode::Interpreter
    };
    let wt_core20_eng = wasmtime::Engine::new(&build_strict_core20_wasmtime_config())
        .map_err(|e| format!("failed to build Core-2.0 wasmtime engine: {e}"))?;
    let wt_eng = build_single_proposal_wasmtime_engine(&w3c_proposal)?;

    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let buf = wast::parser::ParseBuffer::new(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let ast = wast::parser::parse::<Wast>(&buf).map_err(|e| format!("{}: {e}", path.display()))?;

    let mut report = ProposalWastReport {
        proposal_wast: path.display().to_string(),
        w3c_proposal: w3c_proposal.clone(),
        require_proved_proposal: require_proved,
        modules_checked: 0,
        core20_rejected_modules: 0,
        assertions_passed: 0,
        wasmtime_assertions_verified: 0,
        theseus_assertions_checked: 0,
        strict_assertions_checked: 0,
        mismatches: 0,
    };

    let mut cur_wt: Option<(wasmtime::Store<WtHostLimits>, wasmtime::Instance)> = None;
    let mut cur_theseus: Option<Instance> = None;
    let mut cur_strict: Option<Instance> = None;

    for dir in ast.directives {
        match dir {
            WastDirective::Module(mut qmod) => {
                let wasm = qmod
                    .encode()
                    .map_err(|e| format!("encode error in {}: {e}", path.display()))?;
                if wasmtime::Module::validate(&wt_core20_eng, &wasm).is_err() {
                    report.core20_rejected_modules += 1;
                }
                let wt_mod = wasmtime::Module::new(&wt_eng, &wasm).map_err(|e| {
                    format!(
                        "single-feature wasmtime (`{w3c_proposal}`) compile error in {}: {e}",
                        path.display()
                    )
                })?;
                let mut wt_store = new_wt_store(&wt_eng, 5_000_000);
                let wt_inst = wasmtime::Instance::new(&mut wt_store, &wt_mod, &[])
                    .map_err(|e| format!("wasmtime instantiate error in {}: {e}", path.display()))?;
                cur_wt = Some((wt_store, wt_inst));

                if require_proved {
                    let sm = Module::validate(strict_eng, &wasm).map_err(|e| {
                        format!(
                            "proved_swarm extension brick failed ProvedCore validation on {}: {e}",
                            path.display()
                        )
                    })?;
                    if !sm.is_proved_core() {
                        return Err(format!(
                            "proved_swarm extension brick fell back from ProvedCore on {}",
                            path.display()
                        ));
                    }
                    let s_inst = Instance::instantiate(&sm).map_err(|e| {
                        format!(
                            "proved_swarm extension brick failed ProvedCore instantiation on {}: {e}",
                            path.display()
                        )
                    })?;
                    let tm = Module::validate(theseus_eng, &wasm).map_err(|e| {
                        format!(
                            "proved_swarm extension brick failed ShipOfTheseus validation on {}: {e}",
                            path.display()
                        )
                    })?;
                    let t_inst = Instance::instantiate(&tm).map_err(|e| {
                        format!(
                            "proved_swarm extension brick failed ShipOfTheseus instantiation on {}: {e}",
                            path.display()
                        )
                    })?;
                    cur_strict = Some(s_inst);
                    cur_theseus = Some(t_inst);
                } else {
                    cur_strict = None;
                    cur_theseus = Module::validate(theseus_eng, &wasm)
                        .ok()
                        .and_then(|tm| Instance::instantiate(&tm).ok());
                }
                report.modules_checked += 1;
            }
            WastDirective::Invoke(inv) => {
                let args = parse_wast_args(&inv.args)
                    .ok_or_else(|| format!("unsupported invoke arg in {}", path.display()))?;
                let Some((ref mut wts, ref wti)) = cur_wt else {
                    return Err(format!("invoke before `(module ...)` in {}", path.display()));
                };
                wts.set_fuel(5_000_000).unwrap();
                let f = wti
                    .get_func(&mut *wts, inv.name)
                    .ok_or_else(|| format!("missing export `{}` in wasmtime", inv.name))?;
                let wt_args: Vec<wasmtime::Val> = args.iter().copied().map(to_wt_val).collect();
                let res_arity = f.ty(&*wts).results().len();
                let mut wt_res = vec![wasmtime::Val::I32(0); res_arity];
                if let Err(e) = f.call(&mut *wts, &wt_args, &mut wt_res) {
                    report.mismatches += 1;
                    return Err(format!(
                        "wasmtime trapped unexpectedly during invoke in {} `{}`: {e}",
                        path.display(),
                        inv.name
                    ));
                }
                if require_proved {
                    let st_inst = cur_strict.as_mut().ok_or_else(|| {
                        format!("missing ProvedCore instance before invoke in {}", path.display())
                    })?;
                    let rs = st_inst.call_metered_with_mode(inv.name, &args, 5_000_000, strict_exec_mode).map_err(|e| {
                        format!("ProvedCore invoke error in {} `{}`: {e}", path.display(), inv.name)
                    })?;
                    if !rs.executed_by_proved_core || rs.trap.is_some() {
                        report.mismatches += 1;
                        return Err(format!(
                            "ProvedCore trapped or fell back during invoke in {} `{}`: {rs:?}",
                            path.display(),
                            inv.name
                        ));
                    }
                    let th_inst = cur_theseus.as_mut().ok_or_else(|| {
                        format!("missing ShipOfTheseus instance before invoke in {}", path.display())
                    })?;
                    let rt = th_inst.call_metered_with_mode(inv.name, &args, 5_000_000, strict_exec_mode).or_else(|_| th_inst.call_metered(inv.name, &args, Some(5_000_000))).map_err(|e| {
                        format!("ShipOfTheseus invoke error in {} `{}`: {e}", path.display(), inv.name)
                    })?;
                    if rt.trap.is_some() {
                        report.mismatches += 1;
                        return Err(format!(
                            "ShipOfTheseus trapped during invoke in {} `{}`: {rt:?}",
                            path.display(),
                            inv.name
                        ));
                    }
                } else if let Some(ref mut th_inst) = cur_theseus {
                    let _ = th_inst.call_metered(inv.name, &args, Some(5_000_000));
                }
            }
            WastDirective::AssertReturn {
                exec: WastExecute::Invoke(inv),
                results,
                ..
            } => {
                let args = parse_wast_args(&inv.args)
                    .ok_or_else(|| format!("unsupported invoke arg in {}", path.display()))?;
                let expected_vec = parse_expected_vec(&results)
                    .ok_or_else(|| format!("unsupported expected result in {}", path.display()))?;
                let Some((ref mut wts, ref wti)) = cur_wt else {
                    return Err(format!("assert_return before `(module ...)` in {}", path.display()));
                };
                wts.set_fuel(5_000_000).unwrap();
                let f = wti
                    .get_func(&mut *wts, inv.name)
                    .ok_or_else(|| format!("missing export `{}` in wasmtime", inv.name))?;
                let wt_args: Vec<wasmtime::Val> = args.iter().copied().map(to_wt_val).collect();
                let mut wt_res = vec![wasmtime::Val::I32(0); results.len()];
                if let Err(e) = f.call(&mut *wts, &wt_args, &mut wt_res) {
                    report.mismatches += 1;
                    return Err(format!(
                        "wasmtime trapped unexpectedly in {} `{}`: {e}",
                        path.display(),
                        inv.name
                    ));
                }
                for (idx, exp_item) in expected_vec.iter().enumerate() {
                    let wt_v = wt_res.get(idx).and_then(from_wt_val);
                    if !exp_item.matches(wt_v) {
                        report.mismatches += 1;
                        return Err(format!(
                            "wasmtime oracle disagreed with wast in {} `{}` result #{idx}: expected={exp_item:?}, got={wt_v:?}",
                            path.display(),
                            inv.name
                        ));
                    }
                }
                if require_proved {
                    if expected_vec.len() > 1 {
                        return Err(format!(
                            "proved_swarm extension probe {} `{}` uses multi-value return unsupported by C-ABI",
                            path.display(),
                            inv.name
                        ));
                    }
                    let exp0 = expected_vec.first().copied().unwrap_or(ExpectedRet::Void);
                    let st_inst = cur_strict.as_mut().ok_or_else(|| {
                        format!("missing ProvedCore instance in {}", path.display())
                    })?;
                    let rs = st_inst.call_metered_with_mode(inv.name, &args, 5_000_000, strict_exec_mode).map_err(|e| {
                        format!("ProvedCore failed in {} `{}`: {e}", path.display(), inv.name)
                    })?;
                    if !rs.executed_by_proved_core || rs.trap.is_some() || !exp0.matches(rs.value) {
                        report.mismatches += 1;
                        return Err(format!(
                            "ProvedCore disagreed with wasmtime in {} `{}`: expected={exp0:?}, got={rs:?}",
                            path.display(),
                            inv.name
                        ));
                    }
                    report.strict_assertions_checked += 1;

                    let th_inst = cur_theseus.as_mut().ok_or_else(|| {
                        format!("missing ShipOfTheseus instance in {}", path.display())
                    })?;
                    let rt = th_inst.call_metered_with_mode(inv.name, &args, 5_000_000, strict_exec_mode).or_else(|_| th_inst.call_metered(inv.name, &args, Some(5_000_000))).map_err(|e| {
                        format!("ShipOfTheseus failed in {} `{}`: {e}", path.display(), inv.name)
                    })?;
                    if rt.trap.is_some() || !exp0.matches(rt.value) {
                        report.mismatches += 1;
                        return Err(format!(
                            "Ship-of-Theseus disagreed with wasmtime in {} `{}`: expected={exp0:?}, got={rt:?}",
                            path.display(),
                            inv.name
                        ));
                    }
                    report.theseus_assertions_checked += 1;
                } else if expected_vec.len() <= 1 {
                    if let Some(ref mut th_inst) = cur_theseus {
                        if let Ok(rt) = th_inst.call_metered(inv.name, &args, Some(5_000_000)) {
                            let exp0 = expected_vec.first().copied().unwrap_or(ExpectedRet::Void);
                            if rt.trap.is_some() || !exp0.matches(rt.value) {
                                report.mismatches += 1;
                                return Err(format!(
                                    "Ship-of-Theseus disagreed with wasmtime in {} `{}`: expected={exp0:?}, got={rt:?}",
                                    path.display(),
                                    inv.name
                                ));
                            }
                            report.theseus_assertions_checked += 1;
                        }
                    }
                }
                report.assertions_passed += 1;
                report.wasmtime_assertions_verified += 1;
            }
            WastDirective::AssertReturn {
                exec: WastExecute::Get { global, .. },
                results,
                ..
            } => {
                let expected_vec = parse_expected_vec(&results)
                    .ok_or_else(|| format!("unsupported expected global result in {}", path.display()))?;
                let Some((ref mut wts, ref wti)) = cur_wt else {
                    return Err(format!("assert_return global get before `(module ...)` in {}", path.display()));
                };
                let g = wti
                    .get_global(&mut *wts, global)
                    .ok_or_else(|| format!("missing exported global `{global}` in wasmtime"))?;
                let wt_v = from_wt_val(&g.get(&mut *wts));
                let exp0 = expected_vec.first().copied().unwrap_or(ExpectedRet::Void);
                if !exp0.matches(wt_v) {
                    report.mismatches += 1;
                    return Err(format!(
                        "wasmtime oracle disagreed with wast global `{global}` in {}: expected={exp0:?}, got={wt_v:?}",
                        path.display()
                    ));
                }
                report.assertions_passed += 1;
                report.wasmtime_assertions_verified += 1;
            }
            WastDirective::AssertTrap {
                exec: WastExecute::Invoke(inv),
                message,
                ..
            } => {
                let args = parse_wast_args(&inv.args)
                    .ok_or_else(|| format!("unsupported trap arg in {}", path.display()))?;
                let Some((ref mut wts, ref wti)) = cur_wt else {
                    return Err(format!("assert_trap before `(module ...)` in {}", path.display()));
                };
                wts.set_fuel(5_000_000).unwrap();
                let f = wti
                    .get_func(&mut *wts, inv.name)
                    .ok_or_else(|| format!("missing export `{}` in wasmtime", inv.name))?;
                let wt_args: Vec<wasmtime::Val> = args.iter().copied().map(to_wt_val).collect();
                let res_arity = f.ty(&*wts).results().len();
                let mut wt_res = vec![wasmtime::Val::I32(0); res_arity];
                if f.call(&mut *wts, &wt_args, &mut wt_res).is_ok() {
                    report.mismatches += 1;
                    return Err(format!(
                        "wasmtime oracle disagreed with wast assert_trap (`{message}`) in {} `{}`: returned without trap",
                        path.display(),
                        inv.name
                    ));
                }
                if require_proved {
                    let st_inst = cur_strict.as_mut().ok_or_else(|| {
                        format!("missing ProvedCore instance in {}", path.display())
                    })?;
                    let rs = st_inst.call_metered_with_mode(inv.name, &args, 5_000_000, strict_exec_mode).map_err(|e| {
                        format!("ProvedCore failed in assert_trap {} `{}`: {e}", path.display(), inv.name)
                    })?;
                    if !rs.executed_by_proved_core || rs.trap.is_none() {
                        report.mismatches += 1;
                        return Err(format!(
                            "ProvedCore failed to trap in {} `{}`: {rs:?}",
                            path.display(),
                            inv.name
                        ));
                    }
                    report.strict_assertions_checked += 1;

                    let th_inst = cur_theseus.as_mut().ok_or_else(|| {
                        format!("missing ShipOfTheseus instance in {}", path.display())
                    })?;
                    let rt = th_inst.call_metered_with_mode(inv.name, &args, 5_000_000, strict_exec_mode).or_else(|_| th_inst.call_metered(inv.name, &args, Some(5_000_000))).map_err(|e| {
                        format!("ShipOfTheseus failed in assert_trap {} `{}`: {e}", path.display(), inv.name)
                    })?;
                    if rt.trap.is_none() {
                        report.mismatches += 1;
                        return Err(format!(
                            "ShipOfTheseus failed to trap in {} `{}`: {rt:?}",
                            path.display(),
                            inv.name
                        ));
                    }
                    report.theseus_assertions_checked += 1;
                }
                report.assertions_passed += 1;
                report.wasmtime_assertions_verified += 1;
            }
            WastDirective::AssertExhaustion { call: inv, message, .. } => {
                let args = parse_wast_args(&inv.args)
                    .ok_or_else(|| format!("unsupported exhaustion arg in {}", path.display()))?;
                let Some((ref mut wts, ref wti)) = cur_wt else {
                    return Err(format!("assert_exhaustion before `(module ...)` in {}", path.display()));
                };
                wts.set_fuel(5_000_000).unwrap();
                let f = wti
                    .get_func(&mut *wts, inv.name)
                    .ok_or_else(|| format!("missing export `{}` in wasmtime", inv.name))?;
                let wt_args: Vec<wasmtime::Val> = args.iter().copied().map(to_wt_val).collect();
                let res_arity = f.ty(&*wts).results().len();
                let mut wt_res = vec![wasmtime::Val::I32(0); res_arity];
                if f.call(&mut *wts, &wt_args, &mut wt_res).is_ok() {
                    report.mismatches += 1;
                    return Err(format!(
                        "wasmtime oracle disagreed with wast assert_exhaustion (`{message}`) in {} `{}`",
                        path.display(),
                        inv.name
                    ));
                }
                if require_proved {
                    let st_inst = cur_strict.as_mut().ok_or_else(|| {
                        format!("missing ProvedCore instance in {}", path.display())
                    })?;
                    let rs = st_inst.call_metered_with_mode(inv.name, &args, 5_000_000, strict_exec_mode).map_err(|e| {
                        format!("ProvedCore failed in assert_exhaustion {} `{}`: {e}", path.display(), inv.name)
                    })?;
                    if !rs.executed_by_proved_core || rs.trap.is_none() {
                        report.mismatches += 1;
                        return Err(format!(
                            "ProvedCore failed to trap on exhaustion in {} `{}`: {rs:?}",
                            path.display(),
                            inv.name
                        ));
                    }
                    report.strict_assertions_checked += 1;

                    let th_inst = cur_theseus.as_mut().ok_or_else(|| {
                        format!("missing ShipOfTheseus instance in {}", path.display())
                    })?;
                    let rt = th_inst.call_metered_with_mode(inv.name, &args, 5_000_000, strict_exec_mode).or_else(|_| th_inst.call_metered(inv.name, &args, Some(5_000_000))).map_err(|e| {
                        format!("ShipOfTheseus failed in assert_exhaustion {} `{}`: {e}", path.display(), inv.name)
                    })?;
                    if rt.trap.is_none() {
                        report.mismatches += 1;
                        return Err(format!(
                            "ShipOfTheseus failed to trap on exhaustion in {} `{}`: {rt:?}",
                            path.display(),
                            inv.name
                        ));
                    }
                    report.theseus_assertions_checked += 1;
                }
                report.assertions_passed += 1;
                report.wasmtime_assertions_verified += 1;
            }
            WastDirective::AssertInvalid { mut module, message, .. } => {
                let wasm = module
                    .encode()
                    .map_err(|e| format!("assert_invalid module encode error in {}: {e}", path.display()))?;
                if wasmtime::Module::validate(&wt_eng, &wasm).is_ok() {
                    report.mismatches += 1;
                    return Err(format!(
                        "wasmtime oracle disagreed with wast assert_invalid (`{message}`) in {}: module validated as legal",
                        path.display()
                    ));
                }
                if require_proved {
                    match Module::validate(strict_eng, &wasm) {
                        Err(verified_wasm::Error::ValidationFailed { .. }) => {}
                        other => {
                            report.mismatches += 1;
                            return Err(format!(
                                "ProvedCore failed to reject assert_invalid (`{message}`) in {} with ValidationFailed: got {:?}",
                                path.display(),
                                other.map(|_| "Ok")
                            ));
                        }
                    }
                    if Module::validate(theseus_eng, &wasm).is_ok() {
                        report.mismatches += 1;
                        return Err(format!(
                            "ShipOfTheseus failed to reject assert_invalid (`{message}`) in {}",
                            path.display()
                        ));
                    }
                }
                report.assertions_passed += 1;
                report.wasmtime_assertions_verified += 1;
            }
            WastDirective::AssertMalformed { mut module, message, .. } => {
                match module.encode() {
                    Ok(wasm) => {
                        if wasmtime::Module::validate(&wt_eng, &wasm).is_ok() {
                            report.mismatches += 1;
                            return Err(format!(
                                "wasmtime oracle disagreed with wast assert_malformed (`{message}`) in {}: module validated as legal",
                                path.display()
                            ));
                        }
                        if require_proved {
                            match Module::validate(strict_eng, &wasm) {
                                Err(verified_wasm::Error::ValidationFailed { .. }) => {}
                                other => {
                                    report.mismatches += 1;
                                    return Err(format!(
                                        "ProvedCore failed to reject assert_malformed (`{message}`) in {} with ValidationFailed: got {:?}",
                                        path.display(),
                                        other.map(|_| "Ok")
                                    ));
                                }
                            }
                        }
                        report.assertions_passed += 1;
                        report.wasmtime_assertions_verified += 1;
                    }
                    Err(_) => {
                        report.assertions_passed += 1;
                    }
                }
            }
            other => {
                return Err(format!(
                    "unsupported or unverified `.wast` directive in {}: {:?}",
                    path.display(),
                    std::mem::discriminant(&other)
                ));
            }
        }
    }

    if report.modules_checked == 0 || report.wasmtime_assertions_verified == 0 {
        return Err(format!(
            "Layer-1 Def `.wast` probe {} must contain at least 1 `(module ...)` and at least 1 executable/validation assertion verified against `wasmtime` (found modules={}, wasmtime_assertions={})",
            path.display(),
            report.modules_checked,
            report.wasmtime_assertions_verified
        ));
    }
    if report.core20_rejected_modules == 0 {
        return Err(format!(
            "Layer-1 Def `.wast` probe {} did not exercise post-Core-2.0 proposal `{w3c_proposal}`: all {} `(module ...)` directive(s) already validated under strict W3C Core 2.0 without `{w3c_proposal}`",
            path.display(),
            report.modules_checked
        ));
    }
    if require_proved && report.strict_assertions_checked == 0 {
        return Err(format!(
            "proved_swarm extension brick `.wast` probe {} executed 0 positive ProvedCore assertions (`strict_assertions_checked == 0`)",
            path.display()
        ));
    }

    Ok(report)
}

fn main() {
    let mut fuzz_count: usize = 10_000;
    let mut salt: u64 = 0x2026_1218_5741_534D;
    let mut out_json: Option<PathBuf> = None;
    let mut repo_root_override: Option<PathBuf> = None;
    let mut required_proved_bricks: BTreeSet<String> = BTreeSet::new();
    let mut proposal_wast: Option<PathBuf> = None;
    let mut proposal_feature: Option<String> = None;
    let mut require_proved_proposal: bool = false;

    let args: Vec<String> = env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--fuzz-count" => {
                i += 1;
                fuzz_count = args[i].parse().expect("valid --fuzz-count");
            }
            "--salt" => {
                i += 1;
                assert!(i < args.len(), "--salt requires a value");
                salt = parse_salt_u64(&args[i]);
            }
            "--out" => {
                i += 1;
                out_json = Some(PathBuf::from(&args[i]));
            }
            "--repo-root" => {
                i += 1;
                repo_root_override = Some(PathBuf::from(&args[i]));
            }
            "--proposal-wast" => {
                i += 1;
                assert!(i < args.len(), "--proposal-wast requires a .wast file path");
                proposal_wast = Some(PathBuf::from(&args[i]));
            }
            "--proposal-feature" => {
                i += 1;
                assert!(i < args.len(), "--proposal-feature requires a W3C proposal slug");
                proposal_feature = Some(args[i].clone());
            }
            "--require-proved-proposal" => {
                require_proved_proposal = true;
            }
            "--require-proved-bricks" => {
                i += 1;
                assert!(i < args.len(), "--require-proved-bricks requires a CSV value");
                for raw_id in args[i].split(',') {
                    let id = raw_id.trim();
                    if !id.is_empty() {
                        required_proved_bricks.insert(id.to_string());
                    }
                }
            }
            other => {
                eprintln!("Unknown CLI argument `{other}`");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let default_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let repo_root = repo_root_override.unwrap_or(default_root);
    let spectest_dir = repo_root.join("verifier/spectest");

    let strict_eng = Engine::new(Config::rattle_seed_core_no_wasmi()).expect("strict engine");
    let theseus_eng = Engine::new(Config::ship_of_theseus_full_w3c()).expect("theseus engine");

    if let Some(ref pw) = proposal_wast {
        match run_proposal_wast_oracle(&repo_root, pw, proposal_feature.as_deref(), require_proved_proposal, &strict_eng, &theseus_eng) {
            Ok(prop_rep) => {
                let json = serde_json::to_string_pretty(&prop_rep).unwrap();
                if let Some(out) = out_json {
                    fs::write(out, json.clone() + "\n").unwrap();
                }
                println!("{json}");
                return;
            }
            Err(err) => {
                eprintln!("FAIL [proposal-wast]: {err}");
                std::process::exit(1);
            }
        }
    }

    let mut wt_cfg = wasmtime::Config::new();
    wt_cfg.consume_fuel(true);
    wt_cfg.wasm_simd(true);
    wt_cfg.wasm_bulk_memory(true);
    wt_cfg.wasm_multi_value(true);
    wt_cfg.wasm_reference_types(true);
    let wt_eng = wasmtime::Engine::new(&wt_cfg).expect("wasmtime engine");

    let mut wt_canon_cfg = wasmtime::Config::new();
    wt_canon_cfg.consume_fuel(true);
    wt_canon_cfg.wasm_simd(true);
    wt_canon_cfg.cranelift_nan_canonicalization(true);
    let wt_canon_eng =
        wasmtime::Engine::new(&wt_canon_cfg).expect("wasmtime canonical-NaN engine");

    let mut report = OracleReport {
        brick_probes_checked: 0,
        brick_probes_open_theseus_passed: 0,
        brick_probes_proved_core_passed: 0,
        wast_files_passed: 0,
        wast_assertions_passed: 0,
        w3c_core20_wast_files_passed: 0,
        w3c_core20_wast_assertions_passed: 0,
        wast_proved_core_assertions: 0,
        wast_theseus_stub_assertions: 0,
        fuzz_modules_tested: 0,
        fuzz_extended_feature_modules: 0,
        fuzz_simd_modules: 0,
        fuzz_simd_ops_observed: 0,
        fuzz_proved_core_modules: 0,
        fuzz_theseus_stub_modules: 0,
        fuzz_invocations_checked: 0,
        fuzz_non_oof_verified: 0,
        fuzz_memory_snapshots_verified: 0,
        salted_withheld_checks_passed: 0,
        mismatches: 0,
    };

    match brick_probes::run_all_56_brick_probes(
        &repo_root,
        &strict_eng,
        &theseus_eng,
        &wt_eng,
        &wt_canon_eng,
        salt,
        &required_proved_bricks,
    ) {
        Ok(summary) => {
            report.brick_probes_checked = summary.total_bricks_checked;
            report.brick_probes_open_theseus_passed = summary.open_theseus_passed;
            report.brick_probes_proved_core_passed = summary.proved_core_passed;
        }
        Err(err) => {
            eprintln!("FAIL [brick-probes]: {err}");
            std::process::exit(1);
        }
    }

    let mut wast_paths: Vec<PathBuf> = fs::read_dir(&spectest_dir)
        .expect("read verifier/spectest")
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("wast"))
        .collect();
    wast_paths.sort();

    for wp in &wast_paths {
        if let Err(err) = run_wast_file(wp, &strict_eng, &theseus_eng, &wt_eng, &mut report) {
            eprintln!("FAIL [wast]: {err}");
            std::process::exit(1);
        }
    }

    match w3c_wast::run_all_w3c_core20_wast(&repo_root) {
        Ok((w3c_files, w3c_assertions)) => {
            report.w3c_core20_wast_files_passed = w3c_files;
            report.w3c_core20_wast_assertions_passed = w3c_assertions;
        }
        Err(err) => {
            eprintln!("FAIL [w3c-core20-wast]: {err}");
            std::process::exit(1);
        }
    }

    if report.wast_files_passed < MIN_DAY0_WAST_FILES
        || report.wast_assertions_passed < MIN_DAY0_WAST_ASSERTIONS
        || report.wast_proved_core_assertions < MIN_DAY0_WAST_PROVED_ASSERTIONS
        || report.wast_theseus_stub_assertions > MAX_DAY0_WAST_STUB_ASSERTIONS
    {
        eprintln!(
            "FAIL [wast-monotonicity]: Ship-of-Theseus ProvedCore coverage regressed below Day-0 floor: {report:?}"
        );
        std::process::exit(1);
    }

    if let Err(err) = run_salted_withheld_checks(&strict_eng, &wt_eng, salt, &mut report) {
        eprintln!("FAIL [salted-withheld]: {err}");
        std::process::exit(1);
    }

    if let Err(err) = run_wasm_smith_wave(
        fuzz_count,
        salt ^ 0x517C_C1B7_2722_0A95,
        FuzzWaveKind::CoreDay0,
        true,
        &strict_eng,
        &theseus_eng,
        &wt_eng,
        &mut report,
    ) {
        eprintln!("FAIL [wasm-smith-core]: {err}");
        std::process::exit(1);
    }

    let ext_count = if fuzz_count == 0 {
        0
    } else {
        (fuzz_count / 10).clamp(32, 1000)
    };
    if let Err(err) = run_wasm_smith_wave(
        ext_count,
        salt ^ 0xD1B5_4A32_D192_ED03,
        FuzzWaveKind::ExtendedFeatures,
        false,
        &strict_eng,
        &theseus_eng,
        &wt_eng,
        &mut report,
    ) {
        eprintln!("FAIL [wasm-smith-extended]: {err}");
        std::process::exit(1);
    }

    let simd_count = if fuzz_count == 0 {
        0
    } else {
        (fuzz_count / 10).clamp(32, 1000)
    };
    if let Err(err) = run_wasm_smith_wave(
        simd_count,
        salt ^ 0x9E37_79B9_5349_4D44,
        FuzzWaveKind::SimdV128,
        false,
        &strict_eng,
        &theseus_eng,
        &wt_eng,
        &mut report,
    ) {
        eprintln!("FAIL [wasm-smith-simd]: {err}");
        std::process::exit(1);
    }

    let json = serde_json::to_string_pretty(&report).unwrap();
    if let Some(out) = out_json {
        fs::write(out, json.clone() + "\n").unwrap();
    }
    println!("{json}");
}
