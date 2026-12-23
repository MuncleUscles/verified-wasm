//! Per-Brick Isolated Differential Witness Harness for the 56 `wasmi`-Fallback Feature Probes.
//!
//! Eliminates monolithic `.wast` stub-shielding and `DecodeErr::UnsupportedOpcode`
//! stub-deletion grinding across the 56 `wasmi`-routed feature probes (out of 164 total open
//! `UNVERIFIED_STUB` sockets; the other 108 open stubs execute unproved Rattle seed code):
//! - Maps every one of the 56 `wasmi`-fallback `UNVERIFIED_STUB` brick IDs to isolated, minimal W3C `.wasm`
//!   probes using ONLY Day-0 proved instructions plus that brick's exact W3C section/opcode(s).
//! - Single-stage PRs never deadlock against coupled stages:
//!   * Stage 1 (`s1-*`, 9 bricks): `ClaimedTier::Stage1Validate` — verifies salted positive W3C
//!     probes decode & validate in `ProvedCore` (`is_proved_core() == true`, zero `wasmi` fallback)
//!     AND verifies negative malformed/invalid W3C probes are rejected with `ValidationFailed`.
//!   * Stage 2 (`s2-*`, 18 bricks) & Stage 4 SIMD semantics (`s4-simd-*` except JIT, 19 bricks):
//!     `ClaimedTier::Stage2Interpreter` — verifies salted probes validate, instantiate, and execute
//!     in `ProvedCore` (`ExecMode::Interpreter`, `executed_by_proved_core == true`, zero `wasmi`
//!     fallback) matching `wasmtime` across salted inputs, trap vectors, canonical NaNs, and
//!     guest linear memory.
//!   * Stage 3 (`s3-*`, 9 bricks) & `s4-simd-x86-avx2-jit-lowering` (1 brick):
//!     `ClaimedTier::Stage3VerifiedJit` — verifies salted probes validate, compile non-empty
//!     native x86-64 machine code, and execute in `ProvedCore` (`ExecMode::VerifiedJit`,
//!     `executed_by_proved_core == true`, zero `wasmi` fallback) matching `wasmtime` across salted
//!     inputs, trap vectors, canonical NaNs, and guest linear memory.
//! - While an `UNVERIFIED_STUB` brick is `open_bounty`, its isolated probes MUST still pass on
//!   `Theseus` (`ship_of_theseus_stubs: true`) matching `wasmtime`, blocking `UnsupportedOpcode` /
//!   `InvalidTypeByte` stub-deletion regressions on open bricks.

use crate::{SplitMix64, f32_bits_is_nan, f64_bits_is_nan, from_wt_val, to_wt_val, values_match_w3c};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use verified_wasm::{Config, Engine, Error, ExecMode, Instance, Module, Value};

/// Bricks whose underlying W3C instructions already execute in `ProvedCore` on Day 0
/// (still `open_bounty` until extracted into standalone proved socket functions, and
/// permanently locked against reverse-Ship-of-Theseus stub regressions on Day 0).
pub const DAY0_ALREADY_IN_PROVED_CORE: [&str; 8] = [
    "s1-global-section",
    "s2-mem-load16-store16",
    "s2-globals-store",
    "s3-x86-enc-bitscan-popcnt",
    "s3-sfi-4gib-guard-lowering",
    "s3-lower-int-bitcount",
    "s3-lower-mem-load16-store16",
    "s3-lower-globals-mem-grow",
];

pub const ALL_56_UNVERIFIED_STUB_BRICKS: [&str; 56] = [
    // Stage 1 (9)
    "s1-import-section",
    "s1-table-section",
    "s1-global-section",
    "s1-start-section",
    "s1-element-section",
    "s1-instr-float-decoder",
    "s1-instr-simd-prefix-decoder",
    "s1-datacount-section",
    "s1-typecheck-br-table-indirect",
    // Stage 2 (18)
    "s2-mem-load16-store16",
    "s2-mem-bulk-copy-fill",
    "s2-sign-ext-ops",
    "s2-f32-abs-neg-copysign",
    "s2-f64-abs-neg-copysign",
    "s2-f32-add-sub",
    "s2-f32-mul-div-sqrt",
    "s2-f32-min-max-round",
    "s2-f32-comparisons",
    "s2-f64-add-sub",
    "s2-f64-mul-div-sqrt",
    "s2-f64-min-max-round",
    "s2-f64-comparisons",
    "s2-float-int-conversions",
    "s2-globals-store",
    "s2-ctrl-br-table",
    "s2-tables-call-indirect",
    "s2-host-import-trampoline",
    // Stage 3 (9)
    "s3-x86-enc-bitscan-popcnt",
    "s3-x86-enc-sse-avx2-scalar",
    "s3-sfi-4gib-guard-lowering",
    "s3-lower-int-bitcount",
    "s3-lower-mem-load16-store16",
    "s3-lower-globals-mem-grow",
    "s3-lower-fp-canon-ops",
    "s3-lower-br-table",
    "s3-lower-call-indirect",
    // Stage 4 v128 SIMD (20)
    "s4-simd-v128-const-mem",
    "s4-simd-v128-bitwise",
    "s4-simd-i8x16-shuffle-swizzle",
    "s4-simd-splat-all-lanes",
    "s4-simd-extract-replace-lane",
    "s4-simd-i8x16-arith-sat",
    "s4-simd-i8x16-cmp-bitmask",
    "s4-simd-i8x16-shifts",
    "s4-simd-i16x8-arith-sat",
    "s4-simd-i16x8-cmp-shifts",
    "s4-simd-i16x8-extmul-extadd",
    "s4-simd-i32x4-arith-dot",
    "s4-simd-i32x4-cmp-shifts",
    "s4-simd-i32x4-extmul-extadd",
    "s4-simd-i64x2-arith-shifts",
    "s4-simd-i64x2-extmul",
    "s4-simd-f32x4-canon-nan",
    "s4-simd-f64x2-canon-nan",
    "s4-simd-float-int-lanes",
    "s4-simd-x86-avx2-jit-lowering",
];

pub const DAY0_SPINE_OPEN_PROOF_BRICKS: [&str; 108] = [
    "s1-cursor-bounds",
    "s1-leb128-s32",
    "s1-leb128-s64",
    "s1-leb128-u64",
    "s1-leb128-s33-blocktype",
    "s1-magic-version",
    "s1-section-framing",
    "s1-section-ordering",
    "s1-utf8-export-name",
    "s1-valtype-decoder",
    "s1-limits-decoder",
    "s1-type-section",
    "s1-func-section",
    "s1-memory-section",
    "s1-export-section",
    "s1-locals-rle-decoder",
    "s1-memarg-decoder",
    "s1-instr-core-decoder",
    "s1-code-section",
    "s1-data-section",
    "s1-poly-operand-stack",
    "s1-ctrl-label-stack",
    "s1-typecheck-alu-locals",
    "s1-typecheck-memory",
    "s1-typecheck-control-calls",
    "s1-module-validator",
    "s1-config-floats-gate",
    "s2-mem-alloc-init",
    "s2-mem-load-i32",
    "s2-mem-store-i32",
    "s2-mem-load8-store8",
    "s2-mem-load64-store64",
    "s2-mem-size-grow",
    "s2-i32-add-sub-mul",
    "s2-i32-div-s",
    "s2-i32-div-u",
    "s2-i32-rem-s",
    "s2-i32-rem-u",
    "s2-i32-bitwise",
    "s2-i32-shifts",
    "s2-i32-rotates",
    "s2-i32-bitcount",
    "s2-i32-comparisons",
    "s2-i64-add-sub-mul",
    "s2-i64-div-rem-s",
    "s2-i64-div-rem-u",
    "s2-i64-bitwise-shifts",
    "s2-i64-bitcount",
    "s2-i64-comparisons",
    "s2-int-conversions",
    "s2-f32-canon-nan",
    "s2-f64-canon-nan",
    "s2-locals-frame",
    "s2-parametric-ops",
    "s2-ctrl-block-if",
    "s2-ctrl-loop-br",
    "s2-call-frame-stack",
    "s2-interp-step-engine",
    "s2-export-lookup",
    "s2-cabi-validate",
    "s2-cabi-instantiate",
    "s2-cabi-call-metered",
    "s2-cabi-memory-slice",
    "s3-x86-le-imm",
    "s3-x86-enc-mov",
    "s3-x86-enc-extend-cwd",
    "s3-x86-enc-alu32",
    "s3-x86-enc-alu64",
    "s3-x86-enc-div-idiv",
    "s3-x86-enc-shift-rot",
    "s3-x86-enc-cmp-setcc",
    "s3-x86-enc-mem-disp32",
    "s3-x86-enc-sfi-sib",
    "s3-x86-enc-stack-branch",
    "s3-abi-vmctx-layout",
    "s3-sysv-prologue-epilogue",
    "s3-fuel-check-lowering",
    "s3-sfi-bounds-lowering",
    "s3-scratch-vstack-ops",
    "s3-reloc-label-patcher",
    "s3-call-depth-guard-lowering",
    "s3-trap-landing-pads",
    "s3-multi-func-call-linker",
    "s3-lower-const",
    "s3-lower-locals",
    "s3-lower-drop-select-nop",
    "s3-lower-i32-add-sub-mul",
    "s3-lower-i32-div-s",
    "s3-lower-i32-div-u-rem-u",
    "s3-lower-i32-rem-s",
    "s3-lower-i32-bitwise",
    "s3-lower-i32-shifts-rotates",
    "s3-lower-i32-comparisons",
    "s3-lower-i64-add-sub-mul",
    "s3-lower-i64-div-rem",
    "s3-lower-i64-bitwise-shifts",
    "s3-lower-i64-comparisons",
    "s3-lower-int-conversions",
    "s3-lower-mem-load32-store32",
    "s3-lower-mem-load8-store8",
    "s3-lower-mem-load64-store64",
    "s3-lower-block-loop-if",
    "s3-lower-br-br-if-return",
    "s3-lower-direct-call",
    "s3-jit-module-compiler",
    "s3-wx-mmap-mprotect",
    "s3-wx-native-trampoline",
    "s3-cabi-call-jit-metered",
];


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimedTier {
    Stage1Validate,
    Stage2Interpreter,
    Stage3VerifiedJit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MemNanMode {
    ExactBytes,
    F32Lanes,
    F64Lanes,
}

#[derive(Clone, Debug)]
struct ProbeCall {
    export: &'static str,
    args: Vec<Value>,
    expect_trap: bool,
}

struct ExecProbeSpec {
    wasm: Vec<u8>,
    calls: Vec<ProbeCall>,
    check_mem_bytes: usize,
    require_exact_canon_nan: bool,
    mem_nan_mode: MemNanMode,
}

struct Stage1ProbeSpec {
    positive_wasms: Vec<Vec<u8>>,
    negative_wasms: Vec<Vec<u8>>,
    exec_smoke: Option<(&'static str, Vec<Value>)>,
    require_floats_disabled_reject: bool,
}

pub struct BrickProbeSummary {
    pub total_bricks_checked: usize,
    pub open_theseus_passed: usize,
    pub proved_core_passed: usize,
}

pub fn verify_manifest_56_brick_alignment(repo_root: &Path) -> Result<(), String> {
    let manifest_path = repo_root.join("bricks/manifest.json");
    if !manifest_path.is_file() {
        return Ok(());
    }
    let raw = fs::read_to_string(&manifest_path).map_err(|e| e.to_string())?;
    let doc: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let Some(arr) = doc.get("bricks").and_then(|v| v.as_array()) else {
        return Err("bricks/manifest.json missing `bricks` array".into());
    };
    let expected: BTreeSet<&str> = ALL_56_UNVERIFIED_STUB_BRICKS
        .iter()
        .chain(DAY0_SPINE_OPEN_PROOF_BRICKS.iter())
        .copied()
        .collect();
    if expected.len() != 164 {
        return Err("duplicate brick ID in 164-brick OPEN_IMPL probe registry".into());
    }
    let mut manifest_non_day0_non_ratchet: BTreeSet<String> = BTreeSet::new();
    for b in arr {
        let id = b.get("id").and_then(|x| x.as_str()).unwrap_or("");
        let status = b.get("status").and_then(|x| x.as_str()).unwrap_or("");
        let tier = b.get("bounty_tier").and_then(|x| x.as_str()).unwrap_or("");
        let is_ext_def = id.starts_with("s1-ext-")
            || id.starts_with("s2-ext-")
            || id.starts_with("s3-ext-")
            || id.starts_with("s4-ext-");
        if is_ext_def {
            let def_json = repo_root.join("proposals").join(id).join("def.json");
            if !def_json.is_file() {
                return Err(format!(
                    "Layer-1 extension brick `{id}` in bricks/manifest.json lacks `proposals/{id}/def.json`"
                ));
            }
            continue;
        }
        if id.starts_with("s1-c20-")
            || id.starts_with("s2-c20-")
            || id.starts_with("s3-c20-")
            || id.starts_with("s4-c20-")
        {
            continue;
        }
        if status != "proved_day0" && tier != "speed_ratchet" {
            manifest_non_day0_non_ratchet.insert(id.to_string());
        }
    }
    let actual_refs: BTreeSet<&str> = manifest_non_day0_non_ratchet
        .iter()
        .map(String::as_str)
        .collect();
    if actual_refs != expected {
        return Err(format!(
            "56-brick probe registry out of sync with bricks/manifest.json: expected={expected:?}, actual={actual_refs:?}"
        ));
    }
    Ok(())
}

pub fn tier_for_brick(brick_id: &str) -> Option<ClaimedTier> {
    if !ALL_56_UNVERIFIED_STUB_BRICKS.contains(&brick_id)
        && !DAY0_SPINE_OPEN_PROOF_BRICKS.contains(&brick_id)
    {
        return None;
    }
    if brick_id.starts_with("s1-") {
        Some(ClaimedTier::Stage1Validate)
    } else if brick_id.starts_with("s3-") || brick_id == "s4-simd-x86-avx2-jit-lowering" {
        Some(ClaimedTier::Stage3VerifiedJit)
    } else {
        Some(ClaimedTier::Stage2Interpreter)
    }
}

fn parse_wat(src: &str, brick_id: &str) -> Result<Vec<u8>, String> {
    wat::parse_str(src).map_err(|e| format!("WAT parse error in probe `{brick_id}`: {e}"))
}

/// Hand-assembled minimal W3C Core 2.0 binary with explicit Section 12 (`DataCount`)
/// and 1 active Data segment (no passive data segment, avoiding cross-coupling with stub 111).
fn build_datacount_probe_wasm(declared_datacount: u8, word: u32) -> Vec<u8> {
    let wb = word.to_le_bytes();
    vec![
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // magic + version 1
        // Section 1 (Type): 1 func type `() -> i32`
        0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7F,
        // Section 3 (Function): 1 func of type 0
        0x03, 0x02, 0x01, 0x00,
        // Section 5 (Memory): 1 memory min=1 max=1
        0x05, 0x04, 0x01, 0x01, 0x01, 0x01,
        // Section 7 (Export): export "run" -> func 0
        0x07, 0x07, 0x01, 0x03, b'r', b'u', b'n', 0x00, 0x00,
        // Section 12 (DataCount): declared_datacount
        0x0C, 0x01, declared_datacount,
        // Section 10 (Code): 1 body `(i32.load (i32.const 0))`
        0x0A, 0x09, 0x01, 0x07, 0x00, 0x41, 0x00, 0x28, 0x02, 0x00, 0x0B,
        // Section 11 (Data): 1 active segment at offset 0 with 4 bytes `wb`
        0x0B, 0x0A, 0x01, 0x00, 0x41, 0x00, 0x0B, 0x04, wb[0], wb[1], wb[2], wb[3],
    ]
}

/// Section 12 (`DataCount = 2`) paired with Section 11 containing 1 passive segment (`flag = 0x01`):
/// MUST fail validation with `DataCount` segment-count mismatch (not `UnverifiedStubSocket`).
fn build_datacount_passive_mismatch_wasm() -> Vec<u8> {
    vec![
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x04, 0x01, 0x60, 0x00, 0x00,
        0x03, 0x02, 0x01, 0x00,
        0x0C, 0x01, 0x02, // DataCount = 2
        0x0A, 0x04, 0x01, 0x02, 0x00, 0x0B,
        0x0B, 0x05, 0x01, 0x01, 0x02, 0xAA, 0xBB, // Data: count = 1, passive flag = 0x01
    ]
}

/// Section 10 (`Code`) executes `data.drop 0` (`0xFC 0x09 0x00`) WITHOUT Section 12 (`DataCount`):
/// W3C Core 2.0 §3.3.7 requires validation failure whenever `memory.init` or `data.drop` appears without `DataCount`.
fn build_data_drop_without_datacount_wasm() -> Vec<u8> {
    vec![
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x04, 0x01, 0x60, 0x00, 0x00,
        0x03, 0x02, 0x01, 0x00,
        0x05, 0x03, 0x01, 0x00, 0x01, // Section 5 (Memory): 1 memory min=1
        0x0A, 0x07, 0x01, 0x05, 0x00, 0xFC, 0x09, 0x00, 0x0B, // data.drop 0 without Section 12
        0x0B, 0x08, 0x01, 0x00, 0x41, 0x00, 0x0B, 0x02, 0xAA, 0xBB, // Active segment (Day-0 Core-2.0)
    ]
}

/// Section 12 (`DataCount = 1`) with `data.drop 1` (`data_idx == 1 >= 1`) in Section 10 (`Code`).
fn build_data_drop_oob_datacount_wasm() -> Vec<u8> {
    vec![
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x04, 0x01, 0x60, 0x00, 0x00,
        0x03, 0x02, 0x01, 0x00,
        0x05, 0x03, 0x01, 0x00, 0x01, // Section 5 (Memory): 1 memory min=1
        0x0C, 0x01, 0x01, // DataCount = 1
        0x0A, 0x07, 0x01, 0x05, 0x00, 0xFC, 0x09, 0x01, 0x0B, // data.drop 1 (OOB index)
        0x0B, 0x08, 0x01, 0x00, 0x41, 0x00, 0x0B, 0x02, 0xAA, 0xBB, // Active segment (Day-0 Core-2.0)
    ]
}

/// Section 12 (`DataCount = 1`) while Section 11 (`Data`) is omitted (`0` actual segments != `1`).
fn build_datacount_missing_data_section_wasm() -> Vec<u8> {
    vec![
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7F,
        0x03, 0x02, 0x01, 0x00,
        0x0C, 0x01, 0x01, // DataCount = 1, no Section 11!
        0x0A, 0x06, 0x01, 0x04, 0x00, 0x41, 0x2A, 0x0B,
    ]
}

fn build_bad_utf8_import_wasm() -> Vec<u8> {
    vec![
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x04, 0x01, 0x60, 0x00, 0x00,
        // Section 2 (Import): 1 import, invalid UTF-8 module name [0xFF, 0xFE], field "f", func type 0
        0x02, 0x08, 0x01, 0x02, 0xFF, 0xFE, 0x01, b'f', 0x00, 0x00,
    ]
}

fn build_bad_import_kind_wasm() -> Vec<u8> {
    vec![
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00,
        // Section 2 (Import): 1 import, "m"."f", invalid kind tag 0x09
        0x02, 0x07, 0x01, 0x01, b'm', 0x01, b'f', 0x09, 0x00,
    ]
}

fn build_bad_table_reftype_wasm() -> Vec<u8> {
    vec![
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00,
        // Section 4 (Table): 1 table with invalid elemtype 0x7F (i32 instead of funcref 0x70)
        0x04, 0x04, 0x01, 0x7F, 0x00, 0x02,
    ]
}

fn build_bad_global_mut_wasm() -> Vec<u8> {
    vec![
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00,
        // Section 6 (Global): 1 global i32 with invalid mutability byte 0x02
        0x06, 0x06, 0x01, 0x7F, 0x02, 0x41, 0x01, 0x0B,
    ]
}

fn build_stage1_probe(brick_id: &str, rng: &mut SplitMix64) -> Result<Stage1ProbeSpec, String> {
    let k = ((rng.next_u64() & 0x7FFF) as i32) + 13;
    let sfx = (rng.next_u64() & 0xFFFF) as u32;
    match brick_id {
        "s1-import-section" => {
            let p1 = parse_wat(
                &format!(
                    r#"(module
                      (import "env_{sfx}" "fn_{sfx}" (func $imp (param i32) (result i32)))
                      (func (export "id") (param i32) (result i32)
                        (i32.add (local.get 0) (i32.const {k})))
                    )"#
                ),
                brick_id,
            )?;
            let p2 = parse_wat(
                &format!(
                    r#"(module
                      (import "host_{sfx}" "g" (global $g i32))
                      (import "host_{sfx}" "mem" (memory 1 2))
                    )"#
                ),
                brick_id,
            )?;
            Ok(Stage1ProbeSpec {
                positive_wasms: vec![p1, p2],
                negative_wasms: vec![build_bad_utf8_import_wasm(), build_bad_import_kind_wasm()],
                exec_smoke: None,
                require_floats_disabled_reject: false,
            })
        }
        "s1-table-section" => {
            let p1 = parse_wat(
                &format!(
                    r#"(module
                      (table 2 4 funcref)
                      (func (export "run") (param i32) (result i32)
                        (i32.add (local.get 0) (i32.const {k})))
                    )"#
                ),
                brick_id,
            )?;
            let n1 = parse_wat(r#"(module (table 5 2 funcref))"#, brick_id)?;
            Ok(Stage1ProbeSpec {
                positive_wasms: vec![p1],
                negative_wasms: vec![n1, build_bad_table_reftype_wasm()],
                exec_smoke: Some(("run", vec![Value::I32(19)])),
                require_floats_disabled_reject: false,
            })
        }
        "s1-global-section" => {
            let k64 = (rng.next_u64() & 0xFFFF_FFFF) as i64 + 77;
            let p1 = parse_wat(
                &format!(
                    r#"(module
                      (global $g0 i32 (i32.const {k}))
                      (global $g1 (mut i64) (i64.const {k64}))
                      (func (export "run") (param i32) (result i32)
                        (i32.add (local.get 0) (global.get $g0)))
                    )"#
                ),
                brick_id,
            )?;
            let n1 = parse_wat(r#"(module (global i32 (i64.const 1)))"#, brick_id)?;
            let n2 = parse_wat(
                r#"(module (memory 1) (global i32 (i32.load (i32.const 0))))"#,
                brick_id,
            )?;
            Ok(Stage1ProbeSpec {
                positive_wasms: vec![p1],
                negative_wasms: vec![n1, n2, build_bad_global_mut_wasm()],
                exec_smoke: Some(("run", vec![Value::I32(23)])),
                require_floats_disabled_reject: false,
            })
        }
        "s1-start-section" => {
            let p1 = parse_wat(
                &format!(
                    r#"(module
                      (memory (export "memory") 1)
                      (func $boot
                        (i32.store (i32.const 0) (i32.const {k})))
                      (start $boot)
                      (func (export "run") (param i32) (result i32)
                        (i32.add (local.get 0) (i32.load (i32.const 0))))
                    )"#
                ),
                brick_id,
            )?;
            let n1 = parse_wat(r#"(module (func $b (param i32)) (start $b))"#, brick_id)?;
            let n2 = parse_wat(
                r#"(module (func $b (result i32) (i32.const 0)) (start $b))"#,
                brick_id,
            )?;
            let n3 = parse_wat(r#"(module (start 9))"#, brick_id)?;
            Ok(Stage1ProbeSpec {
                positive_wasms: vec![p1],
                negative_wasms: vec![n1, n2, n3],
                exec_smoke: Some(("run", vec![Value::I32(5)])),
                require_floats_disabled_reject: false,
            })
        }
        "s1-element-section" => {
            // Passive funcref element segment in Section 9 without Section 4 coupling
            let p1 = parse_wat(
                &format!(
                    r#"(module
                      (func $f0 (export "run") (param i32) (result i32)
                        (i32.add (local.get 0) (i32.const {k})))
                      (elem func $f0)
                    )"#
                ),
                brick_id,
            )?;
            let n1 = parse_wat(r#"(module (elem func 42))"#, brick_id)?;
            Ok(Stage1ProbeSpec {
                positive_wasms: vec![p1],
                negative_wasms: vec![n1],
                exec_smoke: Some(("run", vec![Value::I32(11)])),
                require_floats_disabled_reject: false,
            })
        }
        "s1-instr-float-decoder" => {
            let f_off = ((k % 97) as f32) * 0.5 + 1.25;
            let d_off = ((k % 83) as f64) * 0.25 + 2.5;
            let p1 = parse_wat(
                &format!(
                    r#"(module
                      (memory (export "memory") 1)
                      (func (export "run") (param $x f32) (result f32)
                        (f32.store (i32.const 0)
                          (f32.copysign
                            (f32.sqrt (f32.abs (f32.add (local.get $x) (f32.const {f_off}))))
                            (f32.convert_i32_s (i32.trunc_sat_f64_s (f64.add (f64.promote_f32 (local.get $x)) (f64.const {d_off}))))))
                        (f64.store (i32.const 8)
                          (f64.mul (f64.load (i32.const 0)) (f64.convert_i64_u (i64.trunc_sat_f32_u (f32.const 4.0)))))
                        (if (f32.le (f32.load (i32.const 0)) (f32.demote_f64 (f64.load (i32.const 8))))
                          (then (nop)))
                        (if (f64.gt (f64.load (i32.const 8)) (f64.const 0.0))
                          (then (drop (i64.reinterpret_f64 (f64.load (i32.const 8))))))
                        (f32.load (i32.const 0)))
                    )"#
                ),
                brick_id,
            )?;
            let n1 = parse_wat(
                r#"(module (func (result f32) (f32.add (i32.const 1) (f32.const 2.0))))"#,
                brick_id,
            )?;
            let n2 = parse_wat(
                r#"(module (memory 1) (func (result f32) (f32.load align=8 (i32.const 0))))"#,
                brick_id,
            )?;
            Ok(Stage1ProbeSpec {
                positive_wasms: vec![p1],
                negative_wasms: vec![n1, n2],
                exec_smoke: Some(("run", vec![Value::F32Bits(2.5f32.to_bits())])),
                require_floats_disabled_reject: true,
            })
        }
        "s1-instr-simd-prefix-decoder" => {
            let p1 = parse_wat(
                &format!(
                    r#"(module
                      (memory (export "memory") 1)
                      (func (export "run") (param i32) (result i32)
                        (v128.store (i32.const 0)
                          (i8x16.shuffle 0 17 2 19 4 21 6 23 8 25 10 27 12 29 14 31
                            (i32x4.add
                              (v128.const i32x4 {k} 2 3 4)
                              (i32x4.replace_lane 1 (i32x4.splat (local.get 0)) (local.get 0)))
                            (v128.load8_lane 3 (i32.const 0) (v128.load32_zero (i32.const 0)))))
                        (v128.store16_lane 2 (i32.const 16)
                          (i32x4.trunc_sat_f32x4_s (f32x4.convert_i32x4_s (v128.load8_splat (i32.const 0)))))
                        (i32.add
                          (i8x16.extract_lane_s 0 (v128.load (i32.const 0)))
                          (i32x4.extract_lane 0 (v128.load (i32.const 0)))))
                    )"#
                ),
                brick_id,
            )?;
            let n1 = parse_wat(
                r#"(module (func (result i32) (i32x4.extract_lane 4 (v128.const i32x4 1 2 3 4))))"#,
                brick_id,
            )?;
            let n2 = parse_wat(
                r#"(module (memory 1) (func (drop (v128.load align=32 (i32.const 0)))))"#,
                brick_id,
            )?;
            let n3 = parse_wat(
                r#"(module (func (result v128) (i8x16.shuffle 32 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 (v128.const i32x4 1 2 3 4) (v128.const i32x4 5 6 7 8))))"#,
                brick_id,
            )?;
            Ok(Stage1ProbeSpec {
                positive_wasms: vec![p1],
                negative_wasms: vec![n1, n2, n3],
                exec_smoke: Some(("run", vec![Value::I32(9)])),
                require_floats_disabled_reject: false,
            })
        }
        "s1-datacount-section" => {
            let word = (rng.next_u64() as u32) | 0x1020_3041;
            Ok(Stage1ProbeSpec {
                positive_wasms: vec![build_datacount_probe_wasm(1, word)],
                negative_wasms: vec![
                    build_datacount_probe_wasm(2, word),
                    build_datacount_passive_mismatch_wasm(),
                    build_data_drop_without_datacount_wasm(),
                    build_data_drop_oob_datacount_wasm(),
                    build_datacount_missing_data_section_wasm(),
                ],
                exec_smoke: Some(("run", vec![])),
                require_floats_disabled_reject: false,
            })
        }
        "s1-typecheck-br-table-indirect" => {
            let k2 = k + 101;
            let p1 = parse_wat(
                &format!(
                    r#"(module
                      (func (export "run") (param i32) (result i32)
                        (block $b1 (result i32)
                          (block $b0 (result i32)
                            (i32.const {k})
                            (local.get 0)
                            (br_table $b0 $b1))
                          (i32.add (i32.const {k2}))))
                    )"#
                ),
                brick_id,
            )?;
            let n1 = parse_wat(
                r#"(module
                  (func (param i32) (result i32)
                    (block $b1 (result i32)
                      (block $b0
                        (i32.const 7)
                        (local.get 0)
                        (br_table $b0 $b1))
                      (i32.const 9)))
                )"#,
                brick_id,
            )?;
            let n2 = parse_wat(
                r#"(module (type $t (func)) (func (i32.const 0) (call_indirect (type $t))))"#,
                brick_id,
            )?;
            let n3 = parse_wat(
                r#"(module (func (param i32) (block (br_table 0 5 (local.get 0)))))"#,
                brick_id,
            )?;
            let n4 = parse_wat(
                r#"(module (func (block (br_table 0 (i64.const 0)))))"#,
                brick_id,
            )?;
            Ok(Stage1ProbeSpec {
                positive_wasms: vec![p1],
                negative_wasms: vec![n1, n2, n3, n4],
                exec_smoke: Some(("run", vec![Value::I32(0)])),
                require_floats_disabled_reject: false,
            })
        }
        _ if DAY0_SPINE_OPEN_PROOF_BRICKS.contains(&brick_id) => {
            let salt32 = (rng.next_u64() & 0x7FFF_FFFF) as u32;
            let p1 = parse_wat(
                &format!(
                    r#"(module
                      (memory (export "memory") 1 2)
                      (data (i32.const 0) "\11\22\33\44")
                      (func $helper (param i32) (result i32)
                        (i32.add (local.get 0) (i32.const {salt32})))
                      (func (export "run") (param i32) (result i32)
                        (local i64)
                        (local.set 1 (i64.extend_i32_u (local.get 0)))
                        (block $b (result i32)
                          (if (i32.eqz (local.get 0))
                            (then (br $b (i32.load (i32.const 0)))))
                          (call $helper (i32.wrap_i64 (local.get 1)))))
                    )"#
                ),
                brick_id,
            )?;
            let n1 = parse_wat(
                r#"(module (func (result i32) (i64.const 1)))"#,
                brick_id,
            )?;
            let n2 = vec![0x00, 0x61, 0x73, 0x6D, 0x02, 0x00, 0x00, 0x00];
            Ok(Stage1ProbeSpec {
                positive_wasms: vec![p1],
                negative_wasms: vec![n1, n2],
                exec_smoke: Some(("run", vec![Value::I32(7)])),
                require_floats_disabled_reject: false,
            })
        }
        _ => Err(format!("unknown Stage 1 brick `{brick_id}`")),
    }
}

/// Builds a two-input 128-bit SIMD isolated probe that uses ONLY Day-0 `i64.store`/`i64.load`,
/// `v128.load`/`v128.store` (root dependency `s4-simd-v128-const-mem`), and the target brick's
/// exact W3C `0xFD` instructions.
fn build_simd_mem_probe(
    brick_id: &str,
    simd_body_wat: &str,
    rng: &mut SplitMix64,
    extra_cases: Vec<[i64; 4]>,
    require_exact_canon_nan: bool,
    mem_nan_mode: MemNanMode,
) -> Result<ExecProbeSpec, String> {
    let return_expr = match mem_nan_mode {
        MemNanMode::ExactBytes => {
            r#"(i64.xor (i64.load (i32.const 32)) (i64.rotl (i64.load (i32.const 40)) (i64.const 19)))"#
        }
        // For FP NaN lane tests, compare all 128 bits via memory_matches (lane-aware on Theseus,
        // exact canonical-NaN bits on ProvedCore) and return a constant tag so x86 -qNaN payload
        // bits in wasmi never cause false scalar divergence on open_bounty bricks.
        MemNanMode::F32Lanes | MemNanMode::F64Lanes => r#"(i64.load (i32.const 0))"#,
    };
    let wat = format!(
        r#"(module
          (memory (export "memory") 1)
          (func (export "run") (param $a0 i64) (param $a1 i64) (param $b0 i64) (param $b1 i64) (result i64)
            (i64.store (i32.const 0) (local.get $a0))
            (i64.store (i32.const 8) (local.get $a1))
            (i64.store (i32.const 16) (local.get $b0))
            (i64.store (i32.const 24) (local.get $b1))
            {simd_body_wat}
            {return_expr}
          )
        )"#
    );
    let wasm = parse_wat(&wat, brick_id)?;
    let mut calls = Vec::new();
    for _ in 0..3 {
        calls.push(ProbeCall {
            export: "run",
            args: vec![
                Value::I64(rng.next_u64() as i64),
                Value::I64(rng.next_u64() as i64),
                Value::I64(rng.next_u64() as i64),
                Value::I64(rng.next_u64() as i64),
            ],
            expect_trap: false,
        });
    }
    for c in extra_cases {
        calls.push(ProbeCall {
            export: "run",
            args: vec![
                Value::I64(c[0]),
                Value::I64(c[1]),
                Value::I64(c[2]),
                Value::I64(c[3]),
            ],
            expect_trap: false,
        });
    }
    Ok(ExecProbeSpec {
        wasm,
        calls,
        check_mem_bytes: 160,
        require_exact_canon_nan,
        mem_nan_mode,
    })
}

fn pack_f32x2(a: f32, b: f32) -> i64 {
    ((a.to_bits() as u64) | ((b.to_bits() as u64) << 32)) as i64
}

fn build_exec_probe(brick_id: &str, rng: &mut SplitMix64) -> Result<ExecProbeSpec, String> {
    let k = ((rng.next_u64() & 0x3FFF) as i32) + 17;
    let sf1 = (((rng.next_u64() % 180) as f32) - 90.0) * 0.25 + 0.125;
    let sf2 = (((rng.next_u64() % 140) as f32) - 70.0) * 0.5 + 1.75;
    let sd1 = (((rng.next_u64() % 300) as f64) - 150.0) * 0.125 + 0.375;
    let sd2 = (((rng.next_u64() % 220) as f64) - 110.0) * 0.25 + 2.125;

    match brick_id {
        "s2-mem-load16-store16" | "s3-lower-mem-load16-store16" => {
            let wasm = parse_wat(
                r#"(module
                  (memory (export "memory") 1)
                  (func (export "rw16") (param $addr i32) (param $v i32) (result i64)
                    (i32.store16 offset=2 (local.get $addr) (local.get $v))
                    (i64.store16 offset=4 (local.get $addr) (i64.extend_i32_u (i32.xor (local.get $v) (i32.const 0xA55A))))
                    (i64.add
                      (i64.add
                        (i64.extend_i32_s (i32.load16_s offset=2 (local.get $addr)))
                        (i64.extend_i32_u (i32.load16_u offset=2 (local.get $addr))))
                      (i64.xor
                        (i64.load16_s offset=4 (local.get $addr))
                        (i64.load16_u offset=4 (local.get $addr))))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "rw16", args: vec![Value::I32(8), Value::I32(0x8001 | (k & 0x7FF))], expect_trap: false },
                    ProbeCall { export: "rw16", args: vec![Value::I32(19), Value::I32(0x7F35 ^ k)], expect_trap: false },
                    ProbeCall { export: "rw16", args: vec![Value::I32(65532), Value::I32(0xCAFE)], expect_trap: true },
                ],
                check_mem_bytes: 64,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-mem-bulk-copy-fill" => {
            let fill_b = (k & 0xFF) | 0x21;
            let wasm = parse_wat(
                &format!(
                    r#"(module
                      (memory (export "memory") 1)
                      (func (export "fill_var") (param $dst i32) (param $val i32) (param $len i32) (result i32)
                        (memory.fill (local.get $dst) (local.get $val) (local.get $len))
                        (i32.xor (i32.load (i32.const 0)) (i32.load (i32.const 260)))
                      )
                      (func (export "bulk") (param $dst i32) (param $src i32) (param $len i32) (result i32)
                        (memory.fill (i32.const 0) (i32.const {fill_b}) (i32.const 32))
                        (i32.store (i32.const 4) (i32.const {k}))
                        (i32.store (i32.const 8) (i32.const 0x13572468))
                        (memory.copy (local.get $dst) (local.get $src) (local.get $len))
                        (i32.xor (i32.load (i32.const 6)) (i32.load (i32.const 16)))
                      )
                    )"#
                ),
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    // Diverse `memory.fill` lengths: 0, 1, 20, 73, 256 bytes + end-of-page 0-byte boundary
                    ProbeCall { export: "fill_var", args: vec![Value::I32(0), Value::I32(0x5A), Value::I32(0)], expect_trap: false },
                    ProbeCall { export: "fill_var", args: vec![Value::I32(3), Value::I32(0xA7), Value::I32(1)], expect_trap: false },
                    ProbeCall { export: "fill_var", args: vec![Value::I32(16), Value::I32(0x3C), Value::I32(20)], expect_trap: false },
                    ProbeCall { export: "fill_var", args: vec![Value::I32(40), Value::I32(0xE1), Value::I32(73)], expect_trap: false },
                    ProbeCall { export: "fill_var", args: vec![Value::I32(128), Value::I32(0x1D9B), Value::I32(256)], expect_trap: false },
                    ProbeCall { export: "fill_var", args: vec![Value::I32(65536), Value::I32(0xFF), Value::I32(0)], expect_trap: false },
                    // Diverse `memory.copy` lengths: 0, 1, 20, 73, 256 bytes + forward & backward overlaps
                    ProbeCall { export: "bulk", args: vec![Value::I32(64), Value::I32(4), Value::I32(0)], expect_trap: false },
                    ProbeCall { export: "bulk", args: vec![Value::I32(65), Value::I32(4), Value::I32(1)], expect_trap: false },
                    ProbeCall { export: "bulk", args: vec![Value::I32(6), Value::I32(4), Value::I32(20)], expect_trap: false },
                    ProbeCall { export: "bulk", args: vec![Value::I32(2), Value::I32(4), Value::I32(20)], expect_trap: false },
                    ProbeCall { export: "bulk", args: vec![Value::I32(180), Value::I32(120), Value::I32(73)], expect_trap: false },
                    ProbeCall { export: "bulk", args: vec![Value::I32(260), Value::I32(128), Value::I32(256)], expect_trap: false },
                    ProbeCall { export: "bulk", args: vec![Value::I32(100), Value::I32(140), Value::I32(256)], expect_trap: false },
                    ProbeCall { export: "bulk", args: vec![Value::I32(65536), Value::I32(65536), Value::I32(0)], expect_trap: false },
                    // OOB traps (dst OOB, src OOB, fill OOB, 32-bit wraparound OOB)
                    ProbeCall { export: "bulk", args: vec![Value::I32(65530), Value::I32(0), Value::I32(16)], expect_trap: true },
                    ProbeCall { export: "bulk", args: vec![Value::I32(0), Value::I32(65500), Value::I32(73)], expect_trap: true },
                    ProbeCall { export: "fill_var", args: vec![Value::I32(65400), Value::I32(0x11), Value::I32(256)], expect_trap: true },
                    ProbeCall { export: "fill_var", args: vec![Value::I32(-8), Value::I32(0x22), Value::I32(16)], expect_trap: true },
                ],
                check_mem_bytes: 640,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-sign-ext-ops" => {
            let wasm = parse_wat(
                r#"(module
                  (func (export "ext_all") (param $x i32) (param $y i64) (result i64)
                    (i64.add
                      (i64.add
                        (i64.extend_i32_s (i32.extend8_s (local.get $x)))
                        (i64.extend_i32_s (i32.extend16_s (local.get $x))))
                      (i64.add
                        (i64.add (i64.extend8_s (local.get $y)) (i64.extend16_s (local.get $y)))
                        (i64.extend32_s (local.get $y))))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "ext_all", args: vec![Value::I32(0x8080 | (k & 0x7F)), Value::I64(-2_147_450_751i64)], expect_trap: false },
                    ProbeCall { export: "ext_all", args: vec![Value::I32(0x7F7F ^ k), Value::I64(0x8000_8080i64)], expect_trap: false },
                    ProbeCall { export: "ext_all", args: vec![Value::I32(-1), Value::I64(0x7FFF_7F7Fi64)], expect_trap: false },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-f32-abs-neg-copysign" => {
            let wasm = parse_wat(
                r#"(module
                  (memory (export "memory") 1)
                  (func (export "bits") (param $a f32) (param $b f32) (result f32)
                    (f32.store (i32.const 0) (f32.abs (local.get $a)))
                    (f32.store (i32.const 4) (f32.neg (local.get $a)))
                    (f32.store (i32.const 8) (f32.copysign (local.get $a) (local.get $b)))
                    (f32.copysign (f32.neg (local.get $a)) (local.get $b))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "bits", args: vec![Value::F32Bits((-sf1).to_bits()), Value::F32Bits((-1.0f32).to_bits())], expect_trap: false },
                    ProbeCall { export: "bits", args: vec![Value::F32Bits((-0.0f32).to_bits()), Value::F32Bits(0.0f32.to_bits())], expect_trap: false },
                    // Bitwise sign-manipulation preserves NaN payload bits per W3C Core §4.3.2
                    ProbeCall { export: "bits", args: vec![Value::F32Bits(0xFF80_1234), Value::F32Bits(1.0f32.to_bits())], expect_trap: false },
                ],
                check_mem_bytes: 16,
                require_exact_canon_nan: true,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-f64-abs-neg-copysign" => {
            let wasm = parse_wat(
                r#"(module
                  (memory (export "memory") 1)
                  (func (export "bits") (param $a f64) (param $b f64) (result f64)
                    (f64.store (i32.const 0) (f64.abs (local.get $a)))
                    (f64.store (i32.const 8) (f64.neg (local.get $a)))
                    (f64.store (i32.const 16) (f64.copysign (local.get $a) (local.get $b)))
                    (f64.copysign (f64.neg (local.get $a)) (local.get $b))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "bits", args: vec![Value::F64Bits((-sd1).to_bits()), Value::F64Bits((-1.0f64).to_bits())], expect_trap: false },
                    ProbeCall { export: "bits", args: vec![Value::F64Bits((-0.0f64).to_bits()), Value::F64Bits(0.0f64.to_bits())], expect_trap: false },
                    ProbeCall { export: "bits", args: vec![Value::F64Bits(0xFFF0_0000_0000_1234), Value::F64Bits(1.0f64.to_bits())], expect_trap: false },
                ],
                check_mem_bytes: 32,
                require_exact_canon_nan: true,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-f32-add-sub" => {
            let wasm = parse_wat(
                r#"(module
                  (func (export "add_sub") (param $a f32) (param $b f32) (param $c f32) (result f32)
                    (f32.sub (f32.add (local.get $a) (local.get $b)) (local.get $c))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "add_sub", args: vec![Value::F32Bits(sf1.to_bits()), Value::F32Bits(sf2.to_bits()), Value::F32Bits(1.25f32.to_bits())], expect_trap: false },
                    ProbeCall { export: "add_sub", args: vec![Value::F32Bits((-0.0f32).to_bits()), Value::F32Bits((-0.0f32).to_bits()), Value::F32Bits(0.0f32.to_bits())], expect_trap: false },
                    ProbeCall { export: "add_sub", args: vec![Value::F32Bits(f32::INFINITY.to_bits()), Value::F32Bits(0.0f32.to_bits()), Value::F32Bits(f32::INFINITY.to_bits())], expect_trap: false },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: true,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-f32-mul-div-sqrt" => {
            let wasm = parse_wat(
                r#"(module
                  (func (export "mds") (param $a f32) (param $b f32) (param $c f32) (result f32)
                    (f32.div (f32.mul (local.get $a) (local.get $b)) (f32.sqrt (local.get $c)))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "mds", args: vec![Value::F32Bits(sf1.to_bits()), Value::F32Bits(sf2.to_bits()), Value::F32Bits(9.0f32.to_bits())], expect_trap: false },
                    ProbeCall { export: "mds", args: vec![Value::F32Bits(0.0f32.to_bits()), Value::F32Bits(1.0f32.to_bits()), Value::F32Bits(0.0f32.to_bits())], expect_trap: false },
                    ProbeCall { export: "mds", args: vec![Value::F32Bits(3.0f32.to_bits()), Value::F32Bits(2.0f32.to_bits()), Value::F32Bits((-4.0f32).to_bits())], expect_trap: false },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: true,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-f32-min-max-round" => {
            let wasm = parse_wat(
                r#"(module
                  (func (export "mm") (param $a f32) (param $b f32) (result f32)
                    (f32.min (local.get $a) (local.get $b)))
                  (func (export "rnd") (param $x f32) (result f32)
                    (f32.max
                      (f32.nearest (local.get $x))
                      (f32.trunc (f32.floor (f32.ceil (local.get $x))))))
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "mm", args: vec![Value::F32Bits(0.0f32.to_bits()), Value::F32Bits((-0.0f32).to_bits())], expect_trap: false },
                    ProbeCall { export: "mm", args: vec![Value::F32Bits(sf1.to_bits()), Value::F32Bits(0xFFC0_0042)], expect_trap: false },
                    ProbeCall { export: "rnd", args: vec![Value::F32Bits(2.5f32.to_bits())], expect_trap: false },
                    ProbeCall { export: "rnd", args: vec![Value::F32Bits(3.5f32.to_bits())], expect_trap: false },
                    ProbeCall { export: "rnd", args: vec![Value::F32Bits(sf2.to_bits())], expect_trap: false },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: true,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-f32-comparisons" => {
            let wasm = parse_wat(
                r#"(module
                  (func (export "cmp_mask") (param $a f32) (param $b f32) (result i32)
                    (i32.or
                      (i32.or
                        (i32.or (f32.eq (local.get $a) (local.get $b))
                                (i32.shl (f32.ne (local.get $a) (local.get $b)) (i32.const 1)))
                        (i32.or (i32.shl (f32.lt (local.get $a) (local.get $b)) (i32.const 2))
                                (i32.shl (f32.gt (local.get $a) (local.get $b)) (i32.const 3))))
                      (i32.or (i32.shl (f32.le (local.get $a) (local.get $b)) (i32.const 4))
                              (i32.shl (f32.ge (local.get $a) (local.get $b)) (i32.const 5))))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "cmp_mask", args: vec![Value::F32Bits(sf1.to_bits()), Value::F32Bits(sf2.to_bits())], expect_trap: false },
                    ProbeCall { export: "cmp_mask", args: vec![Value::F32Bits((-0.0f32).to_bits()), Value::F32Bits(0.0f32.to_bits())], expect_trap: false },
                    ProbeCall { export: "cmp_mask", args: vec![Value::F32Bits(0x7FC0_0000), Value::F32Bits(sf1.to_bits())], expect_trap: false },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-f64-add-sub" => {
            let wasm = parse_wat(
                r#"(module
                  (func (export "add_sub") (param $a f64) (param $b f64) (param $c f64) (result f64)
                    (f64.sub (f64.add (local.get $a) (local.get $b)) (local.get $c))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "add_sub", args: vec![Value::F64Bits(sd1.to_bits()), Value::F64Bits(sd2.to_bits()), Value::F64Bits(0.75f64.to_bits())], expect_trap: false },
                    ProbeCall { export: "add_sub", args: vec![Value::F64Bits((-0.0f64).to_bits()), Value::F64Bits((-0.0f64).to_bits()), Value::F64Bits(0.0f64.to_bits())], expect_trap: false },
                    ProbeCall { export: "add_sub", args: vec![Value::F64Bits(f64::INFINITY.to_bits()), Value::F64Bits(0.0f64.to_bits()), Value::F64Bits(f64::INFINITY.to_bits())], expect_trap: false },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: true,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-f64-mul-div-sqrt" => {
            let wasm = parse_wat(
                r#"(module
                  (func (export "mds") (param $a f64) (param $b f64) (param $c f64) (result f64)
                    (f64.div (f64.mul (local.get $a) (local.get $b)) (f64.sqrt (local.get $c)))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "mds", args: vec![Value::F64Bits(sd1.to_bits()), Value::F64Bits(sd2.to_bits()), Value::F64Bits(16.0f64.to_bits())], expect_trap: false },
                    ProbeCall { export: "mds", args: vec![Value::F64Bits(0.0f64.to_bits()), Value::F64Bits(1.0f64.to_bits()), Value::F64Bits(0.0f64.to_bits())], expect_trap: false },
                    ProbeCall { export: "mds", args: vec![Value::F64Bits(5.0f64.to_bits()), Value::F64Bits(2.0f64.to_bits()), Value::F64Bits((-9.0f64).to_bits())], expect_trap: false },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: true,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-f64-min-max-round" => {
            let wasm = parse_wat(
                r#"(module
                  (func (export "mm") (param $a f64) (param $b f64) (result f64)
                    (f64.min (local.get $a) (local.get $b)))
                  (func (export "rnd") (param $x f64) (result f64)
                    (f64.max
                      (f64.nearest (local.get $x))
                      (f64.trunc (f64.floor (f64.ceil (local.get $x))))))
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "mm", args: vec![Value::F64Bits(0.0f64.to_bits()), Value::F64Bits((-0.0f64).to_bits())], expect_trap: false },
                    ProbeCall { export: "mm", args: vec![Value::F64Bits(sd1.to_bits()), Value::F64Bits(0xFFF8_0000_0000_0099)], expect_trap: false },
                    ProbeCall { export: "rnd", args: vec![Value::F64Bits(2.5f64.to_bits())], expect_trap: false },
                    ProbeCall { export: "rnd", args: vec![Value::F64Bits(3.5f64.to_bits())], expect_trap: false },
                    ProbeCall { export: "rnd", args: vec![Value::F64Bits(sd2.to_bits())], expect_trap: false },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: true,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-f64-comparisons" => {
            let wasm = parse_wat(
                r#"(module
                  (func (export "cmp_mask") (param $a f64) (param $b f64) (result i32)
                    (i32.or
                      (i32.or
                        (i32.or (f64.eq (local.get $a) (local.get $b))
                                (i32.shl (f64.ne (local.get $a) (local.get $b)) (i32.const 1)))
                        (i32.or (i32.shl (f64.lt (local.get $a) (local.get $b)) (i32.const 2))
                                (i32.shl (f64.gt (local.get $a) (local.get $b)) (i32.const 3))))
                      (i32.or (i32.shl (f64.le (local.get $a) (local.get $b)) (i32.const 4))
                              (i32.shl (f64.ge (local.get $a) (local.get $b)) (i32.const 5))))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "cmp_mask", args: vec![Value::F64Bits(sd1.to_bits()), Value::F64Bits(sd2.to_bits())], expect_trap: false },
                    ProbeCall { export: "cmp_mask", args: vec![Value::F64Bits((-0.0f64).to_bits()), Value::F64Bits(0.0f64.to_bits())], expect_trap: false },
                    ProbeCall { export: "cmp_mask", args: vec![Value::F64Bits(0x7FF8_0000_0000_0000), Value::F64Bits(sd1.to_bits())], expect_trap: false },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-float-int-conversions" => {
            let wasm = parse_wat(
                r#"(module
                  (func (export "conv_sat") (param $d f64) (param $f f32) (param $i i32) (param $l i64) (result i64)
                    (i64.xor
                      (i64.add
                        (i64.add
                          (i64.extend_i32_s (i32.trunc_sat_f32_s (local.get $f)))
                          (i64.extend_i32_u (i32.trunc_sat_f32_u (local.get $f))))
                        (i64.add
                          (i64.extend_i32_s (i32.trunc_sat_f64_s (local.get $d)))
                          (i64.extend_i32_u (i32.trunc_sat_f64_u (local.get $d)))))
                      (i64.xor
                        (i64.add
                          (i64.add (i64.trunc_sat_f32_s (local.get $f)) (i64.trunc_sat_f32_u (local.get $f)))
                          (i64.add (i64.trunc_sat_f64_s (local.get $d)) (i64.trunc_sat_f64_u (local.get $d))))
                        (i64.xor
                          (i64.xor
                            (i64.reinterpret_f64 (f64.promote_f32 (f32.reinterpret_i32 (i32.reinterpret_f32 (f32.convert_i32_s (local.get $i))))))
                            (i64.reinterpret_f64 (f64.reinterpret_i64 (i64.reinterpret_f64 (f64.convert_i32_u (local.get $i))))))
                          (i64.xor
                            (i64.extend_i32_u (i32.reinterpret_f32 (f32.demote_f64 (f64.convert_i32_s (local.get $i)))))
                            (i64.xor
                              (i64.extend_i32_u (i32.reinterpret_f32 (f32.convert_i32_u (local.get $i))))
                              (i64.xor
                                (i64.xor
                                  (i64.extend_i32_u (i32.reinterpret_f32 (f32.convert_i64_s (local.get $l))))
                                  (i64.extend_i32_u (i32.reinterpret_f32 (f32.convert_i64_u (local.get $l)))))
                                (i64.xor
                                  (i64.reinterpret_f64 (f64.convert_i64_s (local.get $l)))
                                  (i64.reinterpret_f64 (f64.convert_i64_u (local.get $l))))))))))
                  )
                  (func (export "conv_trunc_all") (param $ps f32) (param $pu f32) (param $ds f64) (param $du f64) (result i64)
                    (i64.add
                      (i64.add
                        (i64.extend_i32_s (i32.trunc_f32_s (local.get $ps)))
                        (i64.extend_i32_u (i32.trunc_f32_u (local.get $pu))))
                      (i64.add
                        (i64.add
                          (i64.extend_i32_s (i32.trunc_f64_s (local.get $ds)))
                          (i64.extend_i32_u (i32.trunc_f64_u (local.get $du))))
                        (i64.add
                          (i64.add (i64.trunc_f32_s (local.get $ps)) (i64.trunc_f32_u (local.get $pu)))
                          (i64.add (i64.trunc_f64_s (local.get $ds)) (i64.trunc_f64_u (local.get $du))))))
                  )
                  (func (export "conv_trap") (param $d f64) (result i32)
                    (i32.trunc_f64_s (local.get $d))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "conv_sat", args: vec![Value::F64Bits(sd1.to_bits()), Value::F32Bits(sf1.to_bits()), Value::I32(k), Value::I64((k as i64) * -137)], expect_trap: false },
                    ProbeCall { export: "conv_sat", args: vec![Value::F64Bits(1.0e30f64.to_bits()), Value::F32Bits((-1.0e30f32).to_bits()), Value::I32(-42), Value::I64(9_007_199_254_740_993)], expect_trap: false },
                    ProbeCall { export: "conv_sat", args: vec![Value::F64Bits(f64::NAN.to_bits()), Value::F32Bits(f32::NAN.to_bits()), Value::I32(7), Value::I64(-1)], expect_trap: false },
                    ProbeCall { export: "conv_trunc_all", args: vec![Value::F32Bits((-17.75f32).to_bits()), Value::F32Bits(42.5f32.to_bits()), Value::F64Bits((-1025.25f64).to_bits()), Value::F64Bits(8192.75f64.to_bits())], expect_trap: false },
                    ProbeCall { export: "conv_trap", args: vec![Value::F64Bits((-42.75f64).to_bits())], expect_trap: false },
                    ProbeCall { export: "conv_trap", args: vec![Value::F64Bits(3.0e12f64.to_bits())], expect_trap: true },
                    ProbeCall { export: "conv_trap", args: vec![Value::F64Bits(f64::NAN.to_bits())], expect_trap: true },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-globals-store" => {
            let wasm = parse_wat(
                &format!(
                    r#"(module
                      (global $c i32 (i32.const {k}))
                      (global $acc (mut i64) (i64.const 100))
                      (func (export "step") (param $dx i32) (result i64)
                        (global.set $acc
                          (i64.add (global.get $acc)
                                   (i64.extend_i32_s (i32.add (local.get $dx) (global.get $c)))))
                        (global.get $acc)
                      )
                    )"#
                ),
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "step", args: vec![Value::I32(15)], expect_trap: false },
                    ProbeCall { export: "step", args: vec![Value::I32(-7)], expect_trap: false },
                    ProbeCall { export: "step", args: vec![Value::I32(99)], expect_trap: false },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-ctrl-br-table" | "s3-lower-br-table" => {
            let v0 = k + 100;
            let v1 = k + 230;
            let v2 = k + 470;
            let vd = k + 910;
            let wasm = parse_wat(
                &format!(
                    r#"(module
                      (func (export "sw") (param $idx i32) (param $x i32) (result i32)
                        (block $def (result i32)
                          (block $b2 (result i32)
                            (block $b1 (result i32)
                              (block $b0 (result i32)
                                (local.get $x)
                                (local.get $idx)
                                (br_table $b0 $b1 $b2 $def))
                              (return (i32.add (i32.const {v0}))))
                            (return (i32.sub (i32.const {v1}))))
                          (return (i32.xor (i32.const {v2}))))
                        (i32.add (i32.const {vd}))
                      )
                    )"#
                ),
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "sw", args: vec![Value::I32(0), Value::I32(11)], expect_trap: false },
                    ProbeCall { export: "sw", args: vec![Value::I32(1), Value::I32(11)], expect_trap: false },
                    ProbeCall { export: "sw", args: vec![Value::I32(2), Value::I32(11)], expect_trap: false },
                    ProbeCall { export: "sw", args: vec![Value::I32(3), Value::I32(11)], expect_trap: false },
                    ProbeCall { export: "sw", args: vec![Value::I32(999), Value::I32(27)], expect_trap: false },
                    ProbeCall { export: "sw", args: vec![Value::I32(-1), Value::I32(5)], expect_trap: false },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-tables-call-indirect" | "s3-lower-call-indirect" => {
            let c0 = (k & 0xFF) + 3;
            let c1 = (k & 0x7F) + 7;
            let wasm = parse_wat(
                &format!(
                    r#"(module
                      (table 4 funcref)
                      (type $u (func (param i32) (result i32)))
                      (type $b (func (param i32 i32) (result i32)))
                      (func $f0 (type $u) (i32.add (local.get 0) (i32.const {c0})))
                      (func $f1 (type $u) (i32.mul (local.get 0) (i32.const {c1})))
                      (func $f2 (type $b) (i32.sub (local.get 0) (local.get 1)))
                      (elem (i32.const 0) $f0 $f1 $f2)
                      (func (export "ind") (param $x i32) (param $slot i32) (result i32)
                        (call_indirect (type $u) (local.get $x) (local.get $slot))
                      )
                    )"#
                ),
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "ind", args: vec![Value::I32(13), Value::I32(0)], expect_trap: false },
                    ProbeCall { export: "ind", args: vec![Value::I32(13), Value::I32(1)], expect_trap: false },
                    // Signature mismatch trap ($f2 has type $b != $u)
                    ProbeCall { export: "ind", args: vec![Value::I32(13), Value::I32(2)], expect_trap: true },
                    // Uninitialized null table slot 3 trap
                    ProbeCall { export: "ind", args: vec![Value::I32(13), Value::I32(3)], expect_trap: true },
                    // Out-of-bounds table index 9 trap
                    ProbeCall { export: "ind", args: vec![Value::I32(13), Value::I32(9)], expect_trap: true },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s2-host-import-trampoline" => {
            // Handled via dedicated run_host_import_trampoline_probe
            let wasm = parse_wat(
                &format!(
                    r#"(module
                      (memory (export "memory") 1)
                      (func $cb (param i32) (result i32)
                        (i32.store (i32.const 0) (i32.add (local.get 0) (i32.const {k})))
                        (i32.load (i32.const 0)))
                      (func (export "tramp") (param i32) (result i32)
                        (call $cb (local.get 0)))
                    )"#
                ),
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![ProbeCall { export: "tramp", args: vec![Value::I32(29)], expect_trap: false }],
                check_mem_bytes: 16,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s3-x86-enc-bitscan-popcnt" | "s3-lower-int-bitcount" => {
            let wasm = parse_wat(
                r#"(module
                  (func (export "bits") (param $x i32) (param $y i64) (result i64)
                    (i64.add
                      (i64.extend_i32_u
                        (i32.add (i32.add (i32.clz (local.get $x)) (i32.ctz (local.get $x)))
                                 (i32.popcnt (local.get $x))))
                      (i64.add (i64.add (i64.clz (local.get $y)) (i64.ctz (local.get $y)))
                               (i64.popcnt (local.get $y))))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "bits", args: vec![Value::I32(0), Value::I64(0)], expect_trap: false },
                    ProbeCall { export: "bits", args: vec![Value::I32(0x0010_8000 ^ (k << 3)), Value::I64(0x0040_0000_0100_0000 ^ (k as i64))], expect_trap: false },
                    ProbeCall { export: "bits", args: vec![Value::I32(-1), Value::I64(i64::MIN)], expect_trap: false },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s3-x86-enc-sse-avx2-scalar" => {
            let wasm = parse_wat(
                r#"(module
                  (func (export "sse") (param $a f32) (param $b f32) (param $c f64) (param $d f64) (result f64)
                    (if (result f64) (f32.lt (f32.add (local.get $a) (local.get $b)) (f32.mul (local.get $a) (f32.const 4.0)))
                      (then (f64.div (f64.sub (local.get $c) (local.get $d)) (f64.const 2.0)))
                      (else (f64.mul (f64.add (local.get $c) (local.get $d)) (f64.const 0.5))))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall {
                        export: "sse",
                        args: vec![
                            Value::F32Bits(sf1.abs().max(1.0).to_bits()),
                            Value::F32Bits(sf2.to_bits()),
                            Value::F64Bits(sd1.to_bits()),
                            Value::F64Bits(sd2.to_bits()),
                        ],
                        expect_trap: false,
                    },
                    ProbeCall {
                        export: "sse",
                        args: vec![
                            Value::F32Bits((-3.5f32).to_bits()),
                            Value::F32Bits(1.25f32.to_bits()),
                            Value::F64Bits(19.5f64.to_bits()),
                            Value::F64Bits((-4.25f64).to_bits()),
                        ],
                        expect_trap: false,
                    },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s3-sfi-4gib-guard-lowering" => {
            let wasm = parse_wat(
                &format!(
                    r#"(module
                      (memory (export "memory") 2 4)
                      (func (export "near") (param $base i32) (result i32)
                        (i32.store offset=24 (local.get $base) (i32.const {k}))
                        (i32.load offset=24 (local.get $base)))
                      (func (export "high_page") (param $base i32) (result i32)
                        (i32.store offset=4096 (local.get $base) (i32.xor (local.get $base) (i32.const {k})))
                        (i32.load offset=4096 (local.get $base)))
                      (func (export "boundary_load") (param $base i32) (result i32)
                        (i32.load offset=0 (local.get $base)))
                      (func (export "wrap64") (param $base i32) (result i32)
                        (i32.load offset=4294967280 (local.get $base)))
                    )"#
                ),
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "near", args: vec![Value::I32(16)], expect_trap: false },
                    // High-page (> 64 KiB) in-bounds store + load inside page 1 (`65664 + 4096 = 69760 < 131072`)
                    ProbeCall { export: "high_page", args: vec![Value::I32(65664)], expect_trap: false },
                    // Exact last valid 4-byte load at end of 2-page memory (`131068..131072`)
                    ProbeCall { export: "boundary_load", args: vec![Value::I32(131068)], expect_trap: false },
                    // Straddling 2-page boundary (`131070 + 4 > 131072`) -> OOB trap!
                    ProbeCall { export: "boundary_load", args: vec![Value::I32(131070)], expect_trap: true },
                    // Page 2 (`[mem_len, max_bytes)` = `131072..262144`) before `memory.grow` -> OOB trap!
                    ProbeCall { export: "high_page", args: vec![Value::I32(131072)], expect_trap: true },
                    // base=32 + offset=0xFFFF_FFF0 == 0x1_0000_0010 (would wrap to 16 under 32-bit math; MUST trap!)
                    ProbeCall { export: "wrap64", args: vec![Value::I32(32)], expect_trap: true },
                    // base=0 + offset=0xFFFF_FFF0 == 0xFFFF_FFF0 -> OOB trap!
                    ProbeCall { export: "wrap64", args: vec![Value::I32(0)], expect_trap: true },
                ],
                check_mem_bytes: 70_000,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s3-lower-globals-mem-grow" => {
            let wasm = parse_wat(
                &format!(
                    r#"(module
                      (memory (export "memory") 1 3)
                      (global $g (mut i32) (i32.const {k}))
                      (func (export "gm") (param $delta_pages i32) (result i32)
                        (global.set $g (i32.add (global.get $g) (memory.grow (local.get $delta_pages))))
                        (i32.add (global.get $g) (i32.mul (memory.size) (i32.const 100)))
                      )
                    )"#
                ),
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "gm", args: vec![Value::I32(1)], expect_trap: false },
                    // Exceeds max_pages=3 -> memory.grow returns -1 without trapping
                    ProbeCall { export: "gm", args: vec![Value::I32(5)], expect_trap: false },
                ],
                check_mem_bytes: 64,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s3-lower-fp-canon-ops" => {
            let wasm = parse_wat(
                r#"(module
                  (func (export "fp32") (param $a f32) (param $b f32) (result f32)
                    (f32.div (f32.add (local.get $a) (local.get $b))
                             (f32.sub (local.get $a) (local.get $a))))
                  (func (export "fp64") (param $a f64) (param $b f64) (result f64)
                    (f64.add (f64.mul (local.get $a) (local.get $b)) (f64.const 1.5)))
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    // x / 0.0 == +-inf, 0.0 / 0.0 == exact canonical 0x7FC0_0000 in ProvedCore
                    ProbeCall { export: "fp32", args: vec![Value::F32Bits(0.0f32.to_bits()), Value::F32Bits(0.0f32.to_bits())], expect_trap: false },
                    ProbeCall { export: "fp32", args: vec![Value::F32Bits(sf1.to_bits()), Value::F32Bits(sf2.to_bits())], expect_trap: false },
                    ProbeCall { export: "fp64", args: vec![Value::F64Bits(sd1.to_bits()), Value::F64Bits(sd2.to_bits())], expect_trap: false },
                    ProbeCall { export: "fp64", args: vec![Value::F64Bits(0.0f64.to_bits()), Value::F64Bits(f64::INFINITY.to_bits())], expect_trap: false },
                ],
                check_mem_bytes: 0,
                require_exact_canon_nan: true,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        // --- Stage 4 v128 SIMD isolated probes (bricks #37..#56) ---
        "s4-simd-v128-const-mem" => {
            let wasm = parse_wat(
                &format!(
                    r#"(module
                      (memory (export "memory") 1)
                      (func (export "cm") (param $addr i32) (param $v i64) (result i64)
                        (i64.store (i32.const 0) (local.get $v))
                        (i64.store (i32.const 8) (i64.rotl (local.get $v) (i64.const 17)))
                        (v128.store (i32.const 16) (v128.const i32x4 {k} -9 42 1024))
                        (v128.store (i32.const 32) (v128.load (local.get $addr)))
                        (v128.store (i32.const 48) (v128.load8x8_s (i32.const 0)))
                        (v128.store (i32.const 64) (v128.load8x8_u (i32.const 0)))
                        (v128.store (i32.const 80) (v128.load16x4_s (i32.const 0)))
                        (v128.store (i32.const 96) (v128.load16x4_u (i32.const 0)))
                        (v128.store (i32.const 112) (v128.load32x2_s (i32.const 0)))
                        (v128.store (i32.const 128) (v128.load32x2_u (i32.const 0)))
                        (v128.store (i32.const 144) (v128.load8_splat (i32.const 1)))
                        (v128.store (i32.const 160) (v128.load16_splat (i32.const 2)))
                        (v128.store (i32.const 176) (v128.load32_splat (i32.const 4)))
                        (v128.store (i32.const 192) (v128.load64_splat (i32.const 0)))
                        (v128.store (i32.const 208) (v128.load32_zero (i32.const 0)))
                        (v128.store (i32.const 224) (v128.load64_zero (i32.const 0)))
                        (v128.store (i32.const 240)
                          (v128.load64_lane 1 (i32.const 8)
                            (v128.load32_lane 2 (i32.const 4)
                              (v128.load16_lane 5 (i32.const 2)
                                (v128.load8_lane 3 (i32.const 1) (v128.load (i32.const 16)))))))
                        (v128.store8_lane 7 (i32.const 256) (v128.load (i32.const 240)))
                        (v128.store16_lane 3 (i32.const 258) (v128.load (i32.const 240)))
                        (v128.store32_lane 1 (i32.const 260) (v128.load (i32.const 240)))
                        (v128.store64_lane 0 (i32.const 264) (v128.load (i32.const 240)))
                        (i64.xor (i64.load (i32.const 32)) (i64.load (i32.const 256)))
                      )
                    )"#
                ),
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall { export: "cm", args: vec![Value::I32(16), Value::I64(0x8122_9344_5566_F788u64 as i64)], expect_trap: false },
                    ProbeCall { export: "cm", args: vec![Value::I32(0), Value::I64(rng.next_u64() as i64)], expect_trap: false },
                    // 16-byte v128.load at 65525 crosses 65536-byte boundary -> OutOfBoundsMemory trap!
                    ProbeCall { export: "cm", args: vec![Value::I32(65525), Value::I64(1)], expect_trap: true },
                ],
                check_mem_bytes: 272,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s4-simd-v128-bitwise" => build_simd_mem_probe(
            brick_id,
            r#"(v128.store (i32.const 32)
                 (v128.bitselect
                   (v128.xor (v128.load (i32.const 0)) (v128.not (v128.load (i32.const 16))))
                   (v128.andnot (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                   (v128.or (v128.load (i32.const 0)) (v128.and (v128.load (i32.const 0)) (v128.load (i32.const 16))))))
               (i32.store (i32.const 48) (v128.any_true (v128.load (i32.const 0))))"#,
            rng,
            vec![[0, 0, -1, -1]],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-i8x16-shuffle-swizzle" => build_simd_mem_probe(
            brick_id,
            r#"(v128.store (i32.const 32)
                 (i8x16.swizzle (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 48)
                 (i8x16.shuffle 15 0 18 3 21 5 24 7 27 9 30 11 2 17 4 19
                   (v128.load (i32.const 0)) (v128.load (i32.const 16))))"#,
            rng,
            // Include indices >= 16 and >= 128 (0x80) to verify W3C OOB zeroing
            vec![[0x0807_0605_0403_0201, 0x100F_0E0D_0C0B_0A09, 0x8015_100F_0201_00FFu64 as i64, 0x1105_0403_1F12_0807]],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-splat-all-lanes" => {
            let wasm = parse_wat(
                r#"(module
                  (memory (export "memory") 1)
                  (func (export "splats") (param $i i32) (param $l i64) (param $f f32) (param $d f64) (result i64)
                    (v128.store (i32.const 0) (i8x16.splat (local.get $i)))
                    (v128.store (i32.const 16) (i16x8.splat (local.get $i)))
                    (v128.store (i32.const 32) (i32x4.splat (local.get $i)))
                    (v128.store (i32.const 48) (i64x2.splat (local.get $l)))
                    (v128.store (i32.const 64) (f32x4.splat (local.get $f)))
                    (v128.store (i32.const 80) (f64x2.splat (local.get $d)))
                    (i64.xor (i64.load (i32.const 0)) (i64.load (i32.const 48)))
                  )
                )"#,
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![ProbeCall {
                    export: "splats",
                    args: vec![
                        Value::I32(k ^ 0x5A3C),
                        Value::I64(rng.next_u64() as i64),
                        Value::F32Bits(sf1.to_bits()),
                        Value::F64Bits(sd1.to_bits()),
                    ],
                    expect_trap: false,
                }],
                check_mem_bytes: 96,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        "s4-simd-extract-replace-lane" => build_simd_mem_probe(
            brick_id,
            r#"(v128.store (i32.const 32)
                 (i64x2.replace_lane 1
                   (i32x4.replace_lane 2
                     (i16x8.replace_lane 5
                       (i8x16.replace_lane 11 (v128.load (i32.const 0))
                         (i32.xor
                           (i8x16.extract_lane_s 3 (v128.load (i32.const 16)))
                           (i8x16.extract_lane_u 7 (v128.load (i32.const 16)))))
                       (i32.xor
                         (i16x8.extract_lane_s 2 (v128.load (i32.const 16)))
                         (i16x8.extract_lane_u 6 (v128.load (i32.const 16)))))
                     (i32x4.extract_lane 1 (v128.load (i32.const 16))))
                   (i64x2.extract_lane 0 (v128.load (i32.const 16)))))
               (v128.store (i32.const 48)
                 (f64x2.replace_lane 0
                   (f32x4.replace_lane 3 (v128.load (i32.const 0))
                     (f32x4.extract_lane 1 (v128.load (i32.const 16))))
                   (f64x2.extract_lane 1 (v128.load (i32.const 16)))))"#,
            rng,
            vec![],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-i8x16-arith-sat" => build_simd_mem_probe(
            brick_id,
            r#"(v128.store (i32.const 32)
                 (i8x16.avgr_u
                   (i8x16.add_sat_s
                     (i8x16.add (v128.load (i32.const 0)) (i8x16.neg (v128.load (i32.const 16))))
                     (i8x16.sub_sat_u (v128.load (i32.const 0)) (v128.load (i32.const 16))))
                   (i8x16.sub_sat_s
                     (i8x16.add_sat_u (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                     (i8x16.sub (v128.load (i32.const 16)) (v128.load (i32.const 0))))))
               (v128.store (i32.const 48)
                 (i8x16.max_u
                   (i8x16.max_s (i8x16.abs (v128.load (i32.const 0))) (v128.load (i32.const 16)))
                   (i8x16.min_u (i8x16.min_s (v128.load (i32.const 0)) (v128.load (i32.const 16))) (v128.load (i32.const 0)))))"#,
            rng,
            vec![[0x7F80_FF00_7F80_FF00u64 as i64, -1, 0x7F80_01FF_7F80_01FF, 0x0102_0304_0506_0708]],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-i8x16-cmp-bitmask" => build_simd_mem_probe(
            brick_id,
            r#"(v128.store (i32.const 32)
                 (i8x16.ge_u
                   (i8x16.lt_s (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                   (i8x16.eq (v128.load (i32.const 0)) (v128.load (i32.const 16)))))
               (v128.store (i32.const 56)
                 (i8x16.ge_s
                   (i8x16.le_u
                     (i8x16.le_s (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                     (i8x16.gt_u (v128.load (i32.const 0)) (v128.load (i32.const 16))))
                   (i8x16.gt_s
                     (i8x16.lt_u (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                     (i8x16.ne (v128.load (i32.const 0)) (v128.load (i32.const 16))))))
               (i32.store (i32.const 48) (i8x16.bitmask (v128.load (i32.const 0))))
               (i32.store (i32.const 52) (i8x16.all_true (v128.load (i32.const 16))))"#,
            rng,
            vec![[-1, -1, -1, -1]],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-i8x16-shifts" => build_simd_mem_probe(
            brick_id,
            &format!(
                r#"(v128.store (i32.const 32)
                     (i8x16.popcnt
                       (i8x16.shr_u
                         (i8x16.shr_s
                           (i8x16.shl (v128.load (i32.const 0)) (i32.const {}))
                           (i32.const 11))
                         (i32.const 9))))"#,
                (k & 7) + 9
            ),
            rng,
            vec![],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-i16x8-arith-sat" => build_simd_mem_probe(
            brick_id,
            r#"(v128.store (i32.const 32)
                 (i16x8.q15mulr_sat_s
                   (i16x8.add_sat_s
                     (i16x8.add
                       (i16x8.mul (v128.load (i32.const 0)) (i16x8.neg (v128.load (i32.const 16))))
                       (i16x8.abs (v128.load (i32.const 0))))
                     (i16x8.add_sat_u (v128.load (i32.const 0)) (v128.load (i32.const 16))))
                   (i16x8.sub_sat_s
                     (i16x8.sub (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                     (i16x8.sub_sat_u (v128.load (i32.const 16)) (v128.load (i32.const 0))))))
               (v128.store (i32.const 48)
                 (i16x8.avgr_u
                   (i16x8.max_u (i16x8.max_s (v128.load (i32.const 0)) (v128.load (i32.const 16))) (v128.load (i32.const 0)))
                   (i16x8.min_u (i16x8.min_s (v128.load (i32.const 0)) (v128.load (i32.const 16))) (v128.load (i32.const 16)))))"#,
            rng,
            // -32768 * -32768 q15 saturation corner case
            vec![[0x8000_8000_7FFF_8000u64 as i64, 0x8000_7FFF_0001_FFFFu64 as i64, 0x8000_8000_7FFF_8000u64 as i64, -1]],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-i16x8-cmp-shifts" => build_simd_mem_probe(
            brick_id,
            &format!(
                r#"(v128.store (i32.const 32)
                     (i16x8.shr_u
                       (i16x8.shr_s
                         (i16x8.shl (v128.load (i32.const 0)) (i32.const {}))
                         (i32.const 19))
                       (i32.const 17)))
                   (v128.store (i32.const 48)
                     (i16x8.ge_u
                       (i16x8.ge_s
                         (i16x8.le_u (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                         (i16x8.le_s (v128.load (i32.const 0)) (v128.load (i32.const 16))))
                       (i16x8.gt_u
                         (i16x8.gt_s (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                         (i16x8.lt_u
                           (i16x8.lt_s (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                           (i16x8.ne (i16x8.eq (v128.load (i32.const 0)) (v128.load (i32.const 16))) (v128.load (i32.const 0)))))))
                   (i32.store (i32.const 64)
                     (i32.xor (i16x8.bitmask (v128.load (i32.const 0)))
                              (i16x8.all_true (v128.load (i32.const 16)))))"#,
                (k & 15) + 17
            ),
            rng,
            vec![],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-i16x8-extmul-extadd" => build_simd_mem_probe(
            brick_id,
            r#"(v128.store (i32.const 32)
                 (i16x8.extmul_low_i8x16_s (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 48)
                 (i16x8.extmul_high_i8x16_u (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 64)
                 (i16x8.extadd_pairwise_i8x16_s (v128.load (i32.const 0))))
               (v128.store (i32.const 80)
                 (i16x8.extadd_pairwise_i8x16_u (v128.load (i32.const 16))))
               (v128.store (i32.const 96)
                 (i16x8.extmul_high_i8x16_s (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 112)
                 (i16x8.extmul_low_i8x16_u (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 128)
                 (i16x8.extend_low_i8x16_s (i16x8.extend_high_i8x16_u (i16x8.extend_high_i8x16_s (i16x8.extend_low_i8x16_u (v128.load (i32.const 0)))))))"#,
            rng,
            vec![],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-i32x4-arith-dot" => build_simd_mem_probe(
            brick_id,
            r#"(v128.store (i32.const 32)
                 (i32x4.add
                   (i32x4.dot_i16x8_s (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                   (i32x4.max_s
                     (i32x4.max_u
                       (i32x4.min_u
                         (i32x4.min_s
                           (i32x4.mul (v128.load (i32.const 0)) (i32x4.neg (v128.load (i32.const 16))))
                           (i32x4.sub (v128.load (i32.const 0)) (v128.load (i32.const 16))))
                         (v128.load (i32.const 16)))
                       (i32x4.abs (v128.load (i32.const 0))))
                     (v128.load (i32.const 0)))))"#,
            rng,
            // -32768 * -32768 + -32768 * -32768 == i32::MIN wrapping in dot_i16x8_s
            vec![[0x8000_8000_8000_8000u64 as i64, -1, 0x8000_8000_8000_8000u64 as i64, 1]],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-i32x4-cmp-shifts" => build_simd_mem_probe(
            brick_id,
            &format!(
                r#"(v128.store (i32.const 32)
                     (i32x4.shr_u
                       (i32x4.shr_s
                         (i32x4.shl (v128.load (i32.const 0)) (i32.const {}))
                         (i32.const 37))
                       (i32.const 33)))
                   (v128.store (i32.const 48)
                     (i32x4.ge_u
                       (i32x4.ge_s
                         (i32x4.le_u (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                         (i32x4.le_s (v128.load (i32.const 0)) (v128.load (i32.const 16))))
                       (i32x4.gt_u
                         (i32x4.gt_s (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                         (i32x4.lt_u
                           (i32x4.lt_s (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                           (i32x4.ne (i32x4.eq (v128.load (i32.const 0)) (v128.load (i32.const 16))) (v128.load (i32.const 0)))))))
                   (i32.store (i32.const 64)
                     (i32.xor (i32x4.bitmask (v128.load (i32.const 0)))
                              (i32x4.all_true (v128.load (i32.const 16)))))"#,
                (k & 31) + 33
            ),
            rng,
            vec![],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-i32x4-extmul-extadd" => build_simd_mem_probe(
            brick_id,
            r#"(v128.store (i32.const 32)
                 (i32x4.extmul_low_i16x8_s (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 48)
                 (i32x4.extmul_high_i16x8_u (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 64)
                 (i32x4.extadd_pairwise_i16x8_s (v128.load (i32.const 0))))
               (v128.store (i32.const 80)
                 (i32x4.extadd_pairwise_i16x8_u (v128.load (i32.const 16))))
               (v128.store (i32.const 96)
                 (i32x4.extmul_high_i16x8_s (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 112)
                 (i32x4.extmul_low_i16x8_u (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 128)
                 (i32x4.extend_low_i16x8_s (i32x4.extend_high_i16x8_u (i32x4.extend_high_i16x8_s (i32x4.extend_low_i16x8_u (v128.load (i32.const 0)))))))"#,
            rng,
            vec![],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-i64x2-arith-shifts" => build_simd_mem_probe(
            brick_id,
            &format!(
                r#"(v128.store (i32.const 32)
                     (i64x2.shr_u
                       (i64x2.shr_s
                         (i64x2.shl
                           (i64x2.add
                             (i64x2.mul (v128.load (i32.const 0)) (i64x2.neg (v128.load (i32.const 16))))
                             (i64x2.abs (i64x2.sub (v128.load (i32.const 0)) (v128.load (i32.const 16)))))
                           (i32.const {}))
                         (i32.const 67))
                       (i32.const 65)))
                   (v128.store (i32.const 48)
                     (i64x2.ge_s
                       (i64x2.le_s
                         (i64x2.gt_s (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                         (i64x2.lt_s (v128.load (i32.const 0)) (v128.load (i32.const 16))))
                       (i64x2.ne
                         (i64x2.eq (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                         (v128.load (i32.const 0)))))
                   (i32.store (i32.const 64)
                     (i32.xor (i64x2.bitmask (v128.load (i32.const 0)))
                              (i64x2.all_true (v128.load (i32.const 16)))))"#,
                (k & 63) + 65
            ),
            rng,
            vec![],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-i64x2-extmul" => build_simd_mem_probe(
            brick_id,
            r#"(v128.store (i32.const 32)
                 (i64x2.extmul_low_i32x4_s (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 48)
                 (i64x2.extmul_high_i32x4_u (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 64)
                 (i8x16.narrow_i16x8_s (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 80)
                 (i16x8.narrow_i32x4_u (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 96)
                 (i64x2.extmul_high_i32x4_s (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 112)
                 (i64x2.extmul_low_i32x4_u (v128.load (i32.const 0)) (v128.load (i32.const 16))))
               (v128.store (i32.const 128)
                 (i8x16.narrow_i16x8_u
                   (i16x8.narrow_i32x4_s (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                   (v128.load (i32.const 0))))
               (v128.store (i32.const 144)
                 (i64x2.extend_low_i32x4_s (i64x2.extend_high_i32x4_u (i64x2.extend_high_i32x4_s (i64x2.extend_low_i32x4_u (v128.load (i32.const 0)))))))"#,
            rng,
            vec![],
            false,
            MemNanMode::ExactBytes,
        ),
        "s4-simd-f32x4-canon-nan" => {
            let a0 = pack_f32x2(sf1, 0.0);
            let a1 = pack_f32x2(-0.0, 9.0);
            let b0 = pack_f32x2(sf2, 0.0);
            let b1 = pack_f32x2(0.0, 4.0);
            let mut spec = build_simd_mem_probe(
                brick_id,
                r#"(v128.store (i32.const 32)
                     (f32x4.div (f32x4.add (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                                (f32x4.sub (v128.load (i32.const 0)) (v128.load (i32.const 16)))))
                   (v128.store (i32.const 48)
                     (f32x4.min (v128.load (i32.const 0)) (v128.load (i32.const 16))))
                   (v128.store (i32.const 64)
                     (f32x4.pmax (f32x4.mul (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                                 (f32x4.sqrt (v128.load (i32.const 16)))))
                   (v128.store (i32.const 80)
                     (f32x4.pmin
                       (f32x4.max (f32x4.abs (v128.load (i32.const 0))) (f32x4.neg (v128.load (i32.const 16))))
                       (f32x4.nearest (f32x4.trunc (f32x4.floor (f32x4.ceil (v128.load (i32.const 0))))))))
                   (v128.store (i32.const 96)
                     (f32x4.ge
                       (f32x4.le (f32x4.lt (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                                 (f32x4.gt (v128.load (i32.const 0)) (v128.load (i32.const 16))))
                       (f32x4.ne (f32x4.eq (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                                 (v128.load (i32.const 0)))))"#,
                rng,
                vec![[a0, a1, b0, b1]],
                true,
                MemNanMode::F32Lanes,
            )?;
            // Replace random bit patterns with controlled finite + canonical-NaN lane vectors
            spec.calls = vec![
                ProbeCall {
                    export: "run",
                    args: vec![Value::I64(a0), Value::I64(a1), Value::I64(b0), Value::I64(b1)],
                    expect_trap: false,
                },
                ProbeCall {
                    export: "run",
                    args: vec![
                        Value::I64(pack_f32x2(3.5, -2.25)),
                        Value::I64(pack_f32x2(16.0, 0.5)),
                        Value::I64(pack_f32x2(1.25, 4.0)),
                        Value::I64(pack_f32x2(4.0, 0.5)),
                    ],
                    expect_trap: false,
                },
            ];
            Ok(spec)
        }
        "s4-simd-f64x2-canon-nan" => {
            let mut spec = build_simd_mem_probe(
                brick_id,
                r#"(v128.store (i32.const 32)
                     (f64x2.div (f64x2.add (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                                (f64x2.sub (v128.load (i32.const 0)) (v128.load (i32.const 16)))))
                   (v128.store (i32.const 48)
                     (f64x2.min (v128.load (i32.const 0)) (v128.load (i32.const 16))))
                   (v128.store (i32.const 64)
                     (f64x2.pmax (f64x2.mul (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                                 (f64x2.sqrt (v128.load (i32.const 16)))))
                   (v128.store (i32.const 80)
                     (f64x2.pmin
                       (f64x2.max (f64x2.abs (v128.load (i32.const 0))) (f64x2.neg (v128.load (i32.const 16))))
                       (f64x2.nearest (f64x2.trunc (f64x2.floor (f64x2.ceil (v128.load (i32.const 0))))))))
                   (v128.store (i32.const 96)
                     (f64x2.ge
                       (f64x2.le (f64x2.lt (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                                 (f64x2.gt (v128.load (i32.const 0)) (v128.load (i32.const 16))))
                       (f64x2.ne (f64x2.eq (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                                 (v128.load (i32.const 0)))))"#,
                rng,
                vec![],
                true,
                MemNanMode::F64Lanes,
            )?;
            spec.calls = vec![
                ProbeCall {
                    export: "run",
                    args: vec![
                        Value::I64(sd1.to_bits() as i64),
                        Value::I64(0.0f64.to_bits() as i64),
                        Value::I64(sd2.to_bits() as i64),
                        Value::I64(0.0f64.to_bits() as i64),
                    ],
                    expect_trap: false,
                },
                ProbeCall {
                    export: "run",
                    args: vec![
                        Value::I64((-0.0f64).to_bits() as i64),
                        Value::I64(25.0f64.to_bits() as i64),
                        Value::I64(0.0f64.to_bits() as i64),
                        Value::I64(9.0f64.to_bits() as i64),
                    ],
                    expect_trap: false,
                },
            ];
            Ok(spec)
        }
        "s4-simd-float-int-lanes" => {
            let mut spec = build_simd_mem_probe(
                brick_id,
                r#"(v128.store (i32.const 32)
                     (i32x4.trunc_sat_f32x4_s (v128.load (i32.const 0))))
                   (v128.store (i32.const 48)
                     (i32x4.trunc_sat_f32x4_u (v128.load (i32.const 0))))
                   (v128.store (i32.const 64)
                     (f32x4.convert_i32x4_s (v128.load (i32.const 16))))
                   (v128.store (i32.const 80)
                     (f64x2.promote_low_f32x4 (f32x4.demote_f64x2_zero (f64x2.promote_low_f32x4 (v128.load (i32.const 0))))))
                   (v128.store (i32.const 96)
                     (f32x4.convert_i32x4_u (v128.load (i32.const 16))))
                   (v128.store (i32.const 112)
                     (i32x4.trunc_sat_f64x2_s_zero (f64x2.convert_low_i32x4_s (v128.load (i32.const 16)))))
                   (v128.store (i32.const 128)
                     (i32x4.trunc_sat_f64x2_u_zero (f64x2.convert_low_i32x4_u (v128.load (i32.const 16)))))"#,
                rng,
                vec![],
                true,
                MemNanMode::F64Lanes,
            )?;
            spec.calls = vec![ProbeCall {
                export: "run",
                args: vec![
                    Value::I64(pack_f32x2(sf1, f32::NAN)),
                    Value::I64(pack_f32x2(1.0e20, -1.0e20)),
                    Value::I64(((k as u32) as u64 | (42u64 << 32)) as i64),
                    Value::I64((((-99i32 as u32) as u64) | (1000u64 << 32)) as i64),
                ],
                expect_trap: false,
            }];
            Ok(spec)
        }
        "s4-simd-x86-avx2-jit-lowering" => {
            let mut spec = build_simd_mem_probe(
                brick_id,
                r#"(v128.store (i32.const 32)
                     (i32x4.add
                       (i8x16.swizzle (v128.load (i32.const 0)) (v128.load (i32.const 16)))
                       (i32x4.shl (v128.load (i32.const 0)) (i32.const 35))))
                   (v128.store (i32.const 48)
                     (i64x2.add (v128.load (i32.const 0)) (v128.load (i32.const 16))))
                   (v128.store (i32.const 64)
                     (f32x4.div (v128.load (i32.const 0)) (v128.load (i32.const 16))))"#,
                rng,
                vec![],
                true,
                MemNanMode::F32Lanes,
            )?;
            spec.calls = vec![ProbeCall {
                export: "run",
                args: vec![
                    Value::I64(pack_f32x2(sf1, 0.0)),
                    Value::I64(0x1105_0403_1F12_0807),
                    Value::I64(pack_f32x2(sf2, 0.0)),
                    Value::I64(0x8015_100F_0201_0004u64 as i64),
                ],
                expect_trap: false,
            }];
            Ok(spec)
        }
        _ if DAY0_SPINE_OPEN_PROOF_BRICKS.contains(&brick_id) => {
            let k = ((rng.next_u64() & 0xFFFF) as i32) | 1;
            let wasm = parse_wat(
                &format!(
                    r#"(module
                      (memory (export "memory") 1 2)
                      (func $mix (param $x i32) (param $y i32) (result i32)
                        (i32.xor
                          (i32.rotl (i32.add (local.get $x) (i32.const {k})) (i32.const 7))
                          (i32.div_s (local.get $x) (local.get $y))))
                      (func (export "run") (param $a i32) (param $b i32) (result i32)
                        (local $acc i64)
                        (i32.store (i32.const 0) (call $mix (local.get $a) (local.get $b)))
                        (local.set $acc (i64.add (i64.extend_i32_s (i32.load (i32.const 0))) (i64.const 13)))
                        (i64.store (i32.const 8) (local.get $acc))
                        (i32.wrap_i64 (i64.load (i32.const 8))))
                      (func (export "oob") (param $off i32) (result i32)
                        (i32.load (local.get $off)))
                    )"#
                ),
                brick_id,
            )?;
            Ok(ExecProbeSpec {
                wasm,
                calls: vec![
                    ProbeCall {
                        export: "run",
                        args: vec![Value::I32(12345), Value::I32(7)],
                        expect_trap: false,
                    },
                    ProbeCall {
                        export: "run",
                        args: vec![Value::I32(-9999), Value::I32(-3)],
                        expect_trap: false,
                    },
                    ProbeCall {
                        export: "run",
                        args: vec![Value::I32(42), Value::I32(0)],
                        expect_trap: true,
                    },
                    ProbeCall {
                        export: "oob",
                        args: vec![Value::I32(65536)],
                        expect_trap: true,
                    },
                ],
                check_mem_bytes: 16,
                require_exact_canon_nan: false,
                mem_nan_mode: MemNanMode::ExactBytes,
            })
        }
        _ => Err(format!("unknown execution probe brick `{brick_id}`")),
    }
}

fn memory_matches(vw: &[u8], wt: &[u8], exact_bits: bool, mode: MemNanMode) -> bool {
    if vw.len() != wt.len() {
        return false;
    }
    if exact_bits || mode == MemNanMode::ExactBytes {
        return vw == wt;
    }
    match mode {
        MemNanMode::ExactBytes => vw == wt,
        MemNanMode::F32Lanes => {
            for (vc, wc) in vw.chunks_exact(4).zip(wt.chunks_exact(4)) {
                let va = u32::from_le_bytes([vc[0], vc[1], vc[2], vc[3]]);
                let wa = u32::from_le_bytes([wc[0], wc[1], wc[2], wc[3]]);
                if f32_bits_is_nan(wa) {
                    if !f32_bits_is_nan(va) {
                        return false;
                    }
                } else if va != wa {
                    return false;
                }
            }
            true
        }
        MemNanMode::F64Lanes => {
            for (vc, wc) in vw.chunks_exact(8).zip(wt.chunks_exact(8)) {
                let va = u64::from_le_bytes(vc.try_into().unwrap());
                let wa = u64::from_le_bytes(wc.try_into().unwrap());
                if f64_bits_is_nan(wa) {
                    if !f64_bits_is_nan(va) {
                        return false;
                    }
                } else if va != wa {
                    return false;
                }
            }
            true
        }
    }
}

fn verify_stage1_brick(
    brick_id: &str,
    must_prove: bool,
    strict_eng: &Engine,
    theseus_eng: &Engine,
    wt_eng: &wasmtime::Engine,
    rng: &mut SplitMix64,
) -> Result<(), String> {
    let spec = build_stage1_probe(brick_id, rng)?;

    for (idx, pos_wasm) in spec.positive_wasms.iter().enumerate() {
        if wasmtime::Module::validate(wt_eng, pos_wasm).is_err() {
            return Err(format!(
                "Internal Stage 1 positive probe #{idx} for `{brick_id}` failed wasmtime validation"
            ));
        }
        let tm = Module::validate(theseus_eng, pos_wasm).map_err(|e| {
            format!(
                "Open/Theseus Stage 1 validation regression on `{brick_id}` positive probe #{idx} (UnverifiedStubSocket deleted or turned into UnsupportedOpcode?): {e}"
            )
        })?;

        if must_prove {
            let sm = Module::validate(strict_eng, pos_wasm).map_err(|e| {
                format!(
                    "Claimed Stage 1 brick `{brick_id}` failed ProvedCore validation on isolated probe #{idx}: {e}"
                )
            })?;
            if !sm.is_proved_core() || sm.unverified_stub_socket().is_some() {
                return Err(format!(
                    "Claimed Stage 1 brick `{brick_id}` still fell back to unverified stub on isolated probe #{idx}"
                ));
            }
        }

        if idx == 0 {
            if let Some((export, ref args)) = spec.exec_smoke {
                let mut ti = Instance::instantiate(&tm)
                    .map_err(|e| format!("Theseus instantiate failed on `{brick_id}`: {e}"))?;
                let rt = ti
                    .call_metered(export, args, Some(100_000))
                    .map_err(|e| format!("Theseus exec failed on `{brick_id}`: {e}"))?;
                let wt_mod = wasmtime::Module::new(wt_eng, pos_wasm).map_err(|e| e.to_string())?;
                let mut wts = wasmtime::Store::new(wt_eng, ());
                wts.set_fuel(100_000).unwrap();
                let wti = wasmtime::Instance::new(&mut wts, &wt_mod, &[]).map_err(|e| e.to_string())?;
                let wf = wti.get_func(&mut wts, export).unwrap();
                let wt_args: Vec<wasmtime::Val> = args.iter().copied().map(to_wt_val).collect();
                let mut wt_res = vec![wasmtime::Val::I32(0); wf.ty(&wts).results().len()];
                wf.call(&mut wts, &wt_args, &mut wt_res)
                    .map_err(|e| format!("wasmtime exec failed on `{brick_id}`: {e}"))?;
                let exp_val = wt_res.first().and_then(from_wt_val);
                if rt.trap.is_some() || !values_match_w3c(rt.value, exp_val) {
                    return Err(format!(
                        "Theseus vs wasmtime mismatch on Stage 1 smoke probe `{brick_id}`: got {:?}, expected {:?}",
                        rt, exp_val
                    ));
                }
            }
        }
    }

    for (idx, neg_wasm) in spec.negative_wasms.iter().enumerate() {
        if wasmtime::Module::validate(wt_eng, neg_wasm).is_ok() {
            return Err(format!(
                "Internal Stage 1 negative probe #{idx} for `{brick_id}` unexpectedly passed wasmtime"
            ));
        }
        if Module::validate(theseus_eng, neg_wasm).is_ok() {
            return Err(format!(
                "Invalid W3C module #{idx} for `{brick_id}` was accepted by VerifiedWasm Theseus validator"
            ));
        }
        if must_prove {
            match Module::validate(strict_eng, neg_wasm) {
                Err(Error::ValidationFailed { .. }) => {}
                Ok(_) => {
                    return Err(format!(
                        "Claimed Stage 1 brick `{brick_id}` accepted malformed/invalid W3C module #{idx} in ProvedCore (dummy skip-bytes decoder rejected)"
                    ));
                }
                Err(other) => {
                    return Err(format!(
                        "Claimed Stage 1 brick `{brick_id}` returned stub/non-validation error on negative probe #{idx}: {other}"
                    ));
                }
            }
        }
    }

    if must_prove && spec.require_floats_disabled_reject {
        let no_fp_eng = Engine::new(Config {
            wasm_floats_enabled: false,
            ..Config::rattle_seed_core_no_wasmi()
        })
        .map_err(|e| e.to_string())?;
        match Module::validate(&no_fp_eng, &spec.positive_wasms[0]) {
            Err(Error::ValidationFailed { .. }) => {}
            other => {
                return Err(format!(
                    "Claimed Stage 1 float decoder `{brick_id}` failed to enforce `wasm_floats_enabled=false`: got {:?}",
                    other.map(|_| "Ok")
                ));
            }
        }
    }

    Ok(())
}

fn verify_host_import_trampoline_brick(
    must_prove: bool,
    strict_eng: &Engine,
    theseus_eng: &Engine,
    wt_eng: &wasmtime::Engine,
    rng: &mut SplitMix64,
) -> Result<(), String> {
    let sfx = (rng.next_u64() & 0xFFFF) as u32;
    let import_wasm = parse_wat(
        &format!(
            r#"(module
              (import "host_{sfx}" "cb" (func $cb (param i32) (result i32)))
              (memory (export "memory") 1)
              (func (export "call_imp") (param i32) (result i32)
                (call $cb (local.get 0)))
            )"#
        ),
        "s2-host-import-trampoline",
    )?;
    if wasmtime::Module::validate(wt_eng, &import_wasm).is_err() {
        return Err("Internal import-call probe failed wasmtime validation".into());
    }
    let tm = Module::validate(theseus_eng, &import_wasm).map_err(|e| {
        format!("Open/Theseus validation regression on `s2-host-import-trampoline`: {e}")
    })?;
    if Instance::instantiate(&tm).is_ok() {
        return Err("Unlinked host import module unexpectedly instantiated with empty imports".into());
    }
    if must_prove {
        let sm = Module::validate(strict_eng, &import_wasm).map_err(|e| {
            format!("Claimed `s2-host-import-trampoline` failed ProvedCore import-call validation: {e}")
        })?;
        if !sm.is_proved_core() {
            return Err("Claimed `s2-host-import-trampoline` fell back to stub during validation".into());
        }
        if Instance::instantiate(&sm).is_ok() {
            return Err(
                "Claimed `s2-host-import-trampoline` instantiated unlinked host import without bindings".into(),
            );
        }
    }
    // Also run the metered intra-module call + memory-reborrow execution probe
    verify_exec_brick(
        "s2-host-import-trampoline",
        ExecMode::Interpreter,
        must_prove,
        strict_eng,
        theseus_eng,
        wt_eng,
        wt_eng,
        rng,
    )
}

#[allow(clippy::too_many_arguments)]
fn verify_exec_brick(
    brick_id: &str,
    mode: ExecMode,
    must_prove: bool,
    strict_eng: &Engine,
    theseus_eng: &Engine,
    wt_eng: &wasmtime::Engine,
    wt_canon_eng: &wasmtime::Engine,
    rng: &mut SplitMix64,
) -> Result<(), String> {
    let spec = build_exec_probe(brick_id, rng)?;
    let use_exact_bits = must_prove && spec.require_exact_canon_nan;
    let ref_wt_eng = if use_exact_bits { wt_canon_eng } else { wt_eng };
    let target_eng = if must_prove { strict_eng } else { theseus_eng };

    let vw_mod = Module::validate(target_eng, &spec.wasm).map_err(|e| {
        if must_prove {
            format!("Claimed brick `{brick_id}` failed ProvedCore validation on isolated probe: {e}")
        } else {
            format!(
                "Open brick `{brick_id}` failed Theseus validation on isolated probe (UnverifiedStubSocket replaced with UnsupportedOpcode?): {e}"
            )
        }
    })?;

    if must_prove && (!vw_mod.is_proved_core() || vw_mod.unverified_stub_socket().is_some()) {
        return Err(format!(
            "Claimed brick `{brick_id}` still fell back to unverified stub during validation"
        ));
    }

    let mut vw_inst = Instance::instantiate(&vw_mod).map_err(|e| {
        format!("Brick `{brick_id}` (must_prove={must_prove}) failed instantiation: {e}")
    })?;

    if must_prove && mode == ExecMode::VerifiedJit {
        let code = vw_inst
            .jit_machine_code()
            .map_err(|e| format!("Claimed Stage 3 JIT brick `{brick_id}` jit_machine_code failed: {e}"))?;
        if code.is_empty() {
            return Err(format!(
                "Claimed Stage 3 JIT brick `{brick_id}` produced empty native x86-64 JIT image"
            ));
        }
    }

    let wt_mod = wasmtime::Module::new(ref_wt_eng, &spec.wasm)
        .map_err(|e| format!("wasmtime compile error on `{brick_id}` probe: {e}"))?;
    let mut wt_store = wasmtime::Store::new(ref_wt_eng, ());
    wt_store.set_fuel(2_000_000).unwrap();
    let wt_inst = wasmtime::Instance::new(&mut wt_store, &wt_mod, &[])
        .map_err(|e| format!("wasmtime instantiate error on `{brick_id}` probe: {e}"))?;

    for (cidx, call) in spec.calls.iter().enumerate() {
        let initial_fuel = 200_000u64;
        let rec = vw_inst
            .call_metered_with_mode(call.export, &call.args, initial_fuel, mode)
            .map_err(|e| {
                format!(
                    "Brick `{brick_id}` (must_prove={must_prove}, mode={mode:?}) failed call #{cidx} `{}`: {e}",
                    call.export
                )
            })?;

        if must_prove {
            if !rec.executed_by_proved_core || rec.unverified_stub_socket.is_some() {
                return Err(format!(
                    "Claimed brick `{brick_id}` fell back to unverified stub during {mode:?} execution on call #{cidx}: {rec:?}"
                ));
            }
            if rec.fuel_remaining.saturating_add(rec.fuel_consumed) != initial_fuel
                || rec.fuel_consumed == 0
            {
                return Err(format!(
                    "Claimed brick `{brick_id}` violated fuel conservation on call #{cidx}: {rec:?}"
                ));
            }
        }

        let wf = wt_inst
            .get_func(&mut wt_store, call.export)
            .ok_or_else(|| format!("missing export `{}` in wasmtime probe `{brick_id}`", call.export))?;
        let wt_args: Vec<wasmtime::Val> = call.args.iter().copied().map(to_wt_val).collect();
        let mut wt_res = vec![wasmtime::Val::I32(0); wf.ty(&wt_store).results().len()];
        let wt_call = wf.call(&mut wt_store, &wt_args, &mut wt_res);

        if call.expect_trap {
            if wt_call.is_ok() {
                return Err(format!(
                    "Internal probe trap vector #{cidx} on `{brick_id}` did not trap in wasmtime"
                ));
            }
            if rec.trap.is_none() {
                return Err(format!(
                    "Brick `{brick_id}` failed to trap on trap vector #{cidx} `{}`: got {rec:?}",
                    call.export
                ));
            }
        } else {
            if let Err(e) = wt_call {
                return Err(format!(
                    "Internal probe call #{cidx} on `{brick_id}` trapped in wasmtime: {e:#}"
                ));
            }
            let exp_val = wt_res.first().and_then(from_wt_val);
            let matched = if use_exact_bits {
                rec.value == exp_val
            } else {
                values_match_w3c(rec.value, exp_val)
            };
            if rec.trap.is_some() || !matched {
                return Err(format!(
                    "Differential mismatch on brick `{brick_id}` ({mode:?}, must_prove={must_prove}) call #{cidx} `{}`: got {rec:?}, wasmtime={exp_val:?}",
                    call.export
                ));
            }
            if spec.check_mem_bytes > 0 {
                let wt_mem = wt_inst
                    .get_memory(&mut wt_store, "memory")
                    .ok_or_else(|| format!("missing `memory` export in `{brick_id}`"))?;
                let wt_slice = &wt_mem.data(&wt_store)[..spec.check_mem_bytes];
                let vw_slice = vw_inst
                    .read_memory(0, spec.check_mem_bytes)
                    .map_err(|e| format!("read_memory failed on `{brick_id}`: {e}"))?;
                if !memory_matches(&vw_slice, wt_slice, use_exact_bits, spec.mem_nan_mode) {
                    return Err(format!(
                        "Linear memory divergence on brick `{brick_id}` ({mode:?}, must_prove={must_prove}) call #{cidx}"
                    ));
                }
            }
        }
    }

    Ok(())
}

pub fn run_all_56_brick_probes(
    repo_root: &Path,
    strict_eng: &Engine,
    theseus_eng: &Engine,
    wt_eng: &wasmtime::Engine,
    wt_canon_eng: &wasmtime::Engine,
    salt: u64,
    required_proved_bricks: &BTreeSet<String>,
) -> Result<BrickProbeSummary, String> {
    verify_manifest_56_brick_alignment(repo_root)?;

    for req_id in required_proved_bricks {
        if tier_for_brick(req_id).is_none() {
            return Err(format!(
                "--require-proved-bricks contains unknown or non-stub brick ID `{req_id}`"
            ));
        }
    }

    let mut rng = SplitMix64::new(salt ^ 0x56_4252_4943_4B53);
    let mut open_theseus_passed = 0usize;
    let mut proved_core_passed = 0usize;

    let mut manifest_proved_swarm: BTreeSet<String> = BTreeSet::new();
    let manifest_p = repo_root.join("bricks/manifest.json");
    if manifest_p.is_file() {
        if let Ok(raw_m) = fs::read_to_string(&manifest_p) {
            if let Ok(doc_m) = serde_json::from_str::<serde_json::Value>(&raw_m) {
                if let Some(arr) = doc_m.get("bricks").and_then(|x| x.as_array()) {
                    for b in arr {
                        if b.get("status").and_then(|x| x.as_str()) == Some("proved_swarm") {
                            if let Some(id_s) = b.get("id").and_then(|x| x.as_str()) {
                                manifest_proved_swarm.insert(id_s.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    for &brick_id in ALL_56_UNVERIFIED_STUB_BRICKS
        .iter()
        .chain(DAY0_SPINE_OPEN_PROOF_BRICKS.iter())
    {
        let must_prove = required_proved_bricks.contains(brick_id)
            || manifest_proved_swarm.contains(brick_id)
            || DAY0_ALREADY_IN_PROVED_CORE.contains(&brick_id)
            || DAY0_SPINE_OPEN_PROOF_BRICKS.contains(&brick_id);
        let tier = tier_for_brick(brick_id).unwrap();
        match tier {
            ClaimedTier::Stage1Validate => {
                verify_stage1_brick(brick_id, must_prove, strict_eng, theseus_eng, wt_eng, &mut rng)?;
            }
            ClaimedTier::Stage2Interpreter => {
                if brick_id == "s2-host-import-trampoline" {
                    verify_host_import_trampoline_brick(
                        must_prove,
                        strict_eng,
                        theseus_eng,
                        wt_eng,
                        &mut rng,
                    )?;
                } else {
                    verify_exec_brick(
                        brick_id,
                        ExecMode::Interpreter,
                        must_prove,
                        strict_eng,
                        theseus_eng,
                        wt_eng,
                        wt_canon_eng,
                        &mut rng,
                    )?;
                }
            }
            ClaimedTier::Stage3VerifiedJit => {
                verify_exec_brick(
                    brick_id,
                    ExecMode::VerifiedJit,
                    must_prove,
                    strict_eng,
                    theseus_eng,
                    wt_eng,
                    wt_canon_eng,
                    &mut rng,
                )?;
            }
        }
        if must_prove {
            proved_core_passed += 1;
        } else {
            open_theseus_passed += 1;
        }
    }

    Ok(BrickProbeSummary {
        total_bricks_checked: ALL_56_UNVERIFIED_STUB_BRICKS.len() + DAY0_SPINE_OPEN_PROOF_BRICKS.len(),
        open_theseus_passed,
        proved_core_passed,
    })
}
