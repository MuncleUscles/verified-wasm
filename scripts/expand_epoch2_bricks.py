#!/usr/bin/env python3
"""Expands `bricks/manifest.json` from 180 Epoch-1 bricks to 270 Full W3C Core 2.0 bricks (+90 sockets),
preserving all carried-over proved swarm bricks and recomputing DAG depths & downstream dependents."""
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
manifest_path = ROOT / "bricks" / "manifest.json"
m = json.loads(manifest_path.read_text(encoding="utf-8"))

existing_bricks = [b for b in m["bricks"] if not str(b["id"]).startswith(("s1-c20-", "s2-c20-", "s3-c20-", "s4-c20-"))]
assert len(existing_bricks) == 180, f"Expected 180 base bricks, got {len(existing_bricks)}"

STAGE_NAMES = {
    1: "Stage 1: Binary Decoder & Bytecode Validator",
    2: "Stage 2: Deterministic Interpreter & C-ABI (libverified_wasm)",
    3: "Stage 3: Single-Pass x86-64 Baseline JIT",
    4: "Stage 4: v128 SIMD & Cycle-Count Speed Ratchets",
}

STANDING_SCORE = m["universal_ratchet_stage2"]["day0_universal_score"]
STRETCH = m["universal_ratchet_stage2"]["stretch_targets"]

def nb(bid, stage, cat, title, deps, sig, req, ens, ratchet=None):
    is_ratchet = ratchet is not None
    if is_ratchet:
        tier = "speed_ratchet"
        pts = 1500
    elif any(k in bid for k in ("validator", "multivalue", "br-table", "call-indirect", "sfi", "two-phase", "wx-", "compose-", "completeness")):
        tier = "deep_structural_proof"
        pts = 1600 if stage == 3 else 1200
    elif any(k in bid for k in ("section", "decoder", "table", "memory", "simd-", "enc-", "cabi-")):
        tier = "structural_brick"
        pts = 600
    else:
        tier = "leaf_opcode"
        pts = 100 if stage in (1, 2) else 250

    rec_lemmas = (
        ["VerifiedWasmLemmas.SfiBounds", "VerifiedWasmLemmas.X86Frame"] if stage in (3, 4)
        else (["VerifiedWasmLemmas.FuelMonotone"] if stage == 2 else ["VerifiedWasmLemmas.Leb128Bits"])
    )
    opt_entry = {
        "status": "OPEN_OPTIMISE" if is_ratchet else "LOCKED_UNTIL_IMPL",
        "kind": "architectural_ratchet" if is_ratchet else "socket_ratchet",
        "stage_id": "wasm-core20-x86-64-universal-9w-v2",
        "current_rung": 0,
        "min_improvement_bps": 200,
        "min_step_delta": 250,
        "min_step_delta_ir": 250,
        "max_workload_regression_bps": 2000,
        "metric": "cg_universal_score",
        "formula": "(mean_9 + worst_9) // 2",
        "sub_focus_metric": ratchet["metric"] if is_ratchet else "cg_universal_score",
        "standing_score": STANDING_SCORE,
        "standing_ir": STANDING_SCORE,
        "stretch_targets": dict(STRETCH),
        "stretch_targets_ir": dict(STRETCH),
        "rung_history": [],
    }
    if is_ratchet and "replaces" in ratchet:
        opt_entry["replaces"] = ratchet["replaces"]

    item = {
        "id": bid,
        "stage": stage,
        "stage_name": STAGE_NAMES[stage],
        "category": cat,
        "title": title,
        "dependencies": deps,
        "upstream_reuse_royalty_bps": 2000,
        "status": "open_bounty",
        "rattle_signature": sig,
        "requires": req,
        "ensures": ens,
        "day0_module": None,
        "bounty_points_range": [225, 1200] if is_ratchet else [150, 900],
    }
    if is_ratchet:
        item["ratchet"] = ratchet
    item.update({
        "dag_depth": 0,
        "downstream_dependents": [],
        "downstream_count": 0,
        "socket_id": f"socket::{bid}",
        "compile_against": "socket_contract_only",
        "hour1_unlocked": True,
        "spine_status": "SPEED_RATCHET_TARGET" if is_ratchet else "UNVERIFIED_STUB",
        "shared_lemma_royalty_bps": 2000,
        "recommended_lemmas": rec_lemmas,
        "refutation_bounty_eligible": not is_ratchet,
        "inFlightPRs": [],
        "bounty_tier": tier,
        "base_points": pts,
        "aging_multiplier_schedule": {"0h": 1.0, "48h": 1.25, "96h": 1.5, "168h": 2.0},
        "ci_envelope": {
            "max_hot_path_allocs": 0,
            "max_brick_loc": 400,
            "max_binary_delta_kb": 32,
            "max_antt_check_sec": 30.0,
            "clean_code_supersede_enabled": True,
        },
        "lifecycle": {
            "active_layer": "optimise" if is_ratchet else "impl",
            "def": {
                "status": "sealed_day0",
                "author": "epoch2-core20-spec",
                "contract_immutable": True,
                "refutation_eligible": not is_ratchet,
            },
            "impl": (
                {"status": "architectural_ratchet", "author": None, "module": None}
                if is_ratchet
                else {"status": "OPEN_IMPL", "author": None, "module": None}
            ),
            "optimise": opt_entry,
        },
        "royalty_chain": {
            "cross_layer_royalty_bps": 2000,
            "def_author": "epoch2-core20-spec",
            "impl_author": None,
            "lemma_modules": list(rec_lemmas),
            "optimise_rung_authors": [],
        },
    })
    return item

NEW_EPOCH2_BRICKS = [
    # STAGE 1 (+20)
    nb("s1-c20-reftype-valtype", 1, "types-limits",
       "Full 7-type W3C Core 2.0 `ValType` (`i32`, `i64`, `f32`, `f64`, `v128`, `funcref` `0x70`, `externref` `0x6F`) decoder",
       ["s1-cursor-bounds"],
       "pub fn decode_c20_valtype_byte(bytes: &[u8], pos: usize) -> Option<(C20ValType, usize)>",
       "pos ≤ length bytes.now", "MatchesCore20ValTypeEncoding bytes.now pos result"),
    nb("s1-c20-multivalue-functype", 1, "types-limits",
       "Arbitrary `[t1*] -> [t2*]` multi-value `0x60` function signature decoder lifting single-result restriction",
       ["s1-c20-reftype-valtype", "s1-leb128-u32"],
       "pub fn decode_c20_multivalue_functype(bytes: &[u8], pos: usize) -> Option<(C20FuncType, usize)>",
       "pos ≤ length bytes.now", "MatchesCore20MultiValueFuncType bytes.now pos result"),
    nb("s1-c20-blocktype-typeidx", 1, "types-limits",
       "Multi-value `s33` type-index `BlockType` (`[t1*] -> [t2*]`) & inline value-type resolver",
       ["s1-leb128-s33-blocktype", "s1-c20-multivalue-functype"],
       "pub fn resolve_c20_s33_blocktype(types: &[C20FuncType], raw_bt: i64) -> Option<C20FuncType>",
       "⊤", "MatchesSpecBlockTypeSig types.now raw_bt result"),
    nb("s1-c20-import-table-global-mem", 1, "sections",
       "Full Section 2 `Import` (`func`, `table` `funcref`/`externref`, `mem`, `global`) binary decoder",
       ["s1-c20-reftype-valtype", "s1-leb128-u32"],
       "pub fn decode_c20_import_section_full(bytes: &[u8], pos: usize, end: usize) -> Option<Vec<C20Import>>",
       "pos ≤ end × end ≤ length bytes.now", "MatchesCore20ImportSection bytes.now pos end result"),
    nb("s1-c20-multitable-section", 1, "sections",
       "Full Section 4 multi-table `TableType` (`funcref`/`externref`, `Limits`) decoder & `min <= max` validator",
       ["s1-c20-reftype-valtype", "s1-leb128-u32"],
       "pub fn decode_c20_multitable_section(bytes: &[u8], pos: usize, end: usize) -> Option<Vec<C20TableType>>",
       "pos ≤ end × end ≤ length bytes.now", "MatchesCore20TableSection bytes.now pos end result"),
    nb("s1-c20-start-section", 1, "sections",
       "Section 8 `Start` (`[] -> []` signature & single-occurrence) decoder & validator",
       ["s1-leb128-u32", "s1-c20-multivalue-functype"],
       "pub fn validate_c20_start_section(func_types: &[C20FuncType], start_idx: u32) -> bool",
       "⊤", "result ≡ VerifiedWasmSpec.Validation.validate_start func_types.now start_idx"),
    nb("s1-c20-elem-eight-encodings", 1, "sections",
       "Full Section 9 all-8 Core 2.0 active, passive & declarative element segment encodings (`0x00..0x07`)",
       ["s1-c20-multitable-section", "s1-leb128-u32"],
       "pub fn decode_c20_element_segments_v2(bytes: &[u8], pos: usize, end: usize) -> Option<Vec<C20ElemSeg>>",
       "pos ≤ end × end ≤ length bytes.now", "MatchesCore20ElemSectionAll8Modes bytes.now pos end result"),
    nb("s1-c20-datacount-section", 1, "sections",
       "Section 12 `DataCount` binary ordering (`9 -> 12 -> 10 -> 11`) & `memory.init`/`data.drop` gate validator",
       ["s1-leb128-u32"],
       "pub fn decode_c20_datacount_section(bytes: &[u8], pos: usize, end: usize) -> Option<u32>",
       "pos ≤ end × end ≤ length bytes.now", "MatchesCore20DataCountSection bytes.now pos end result"),
    nb("s1-c20-data-active-passive", 1, "sections",
       "Full Section 11 active (`0x00`, `0x02`) & passive (`0x01`) data segments + `DataCount` exact-match check",
       ["s1-c20-datacount-section", "s1-leb128-u32"],
       "pub fn decode_c20_data_segments_v2(bytes: &[u8], pos: usize, end: usize, expected_dc: Option<u32>) -> Option<Vec<C20DataSeg>>",
       "pos ≤ end × end ≤ length bytes.now", "MatchesCore20DataSectionAndDataCount bytes.now pos end expected_dc result"),
    nb("s1-c20-global-ref-v128-init", 1, "sections",
       "Constant initializer validator (`i32/i64/f32/f64/v128.const`, `ref.null`, `ref.func`, imported immutable `global.get`)",
       ["s1-c20-reftype-valtype", "s1-c20-import-table-global-mem"],
       "pub fn validate_c20_const_init_expr(imported_globals: &[C20GlobalType], expr: &[C20Op], expected: C20ValType) -> bool",
       "⊤", "result ≡ VerifiedWasmSpec.Validation.is_const_expr_of_type imported_globals.now expr.now expected"),
    nb("s1-c20-elem-func-declarations", 1, "typechecker",
       "W3C `C.refs` declared-function-index set from exports, globals & element segments gating `ref.func` in code bodies",
       ["s1-c20-elem-eight-encodings", "s1-c20-global-ref-v128-init"],
       "pub fn collect_c20_declared_func_refs(m: &C20Module) -> Vec<bool>",
       "⊤", "MatchesW3CDeclaredFuncRefs (to_spec_c20_mod m.now) result"),
    nb("s1-c20-instr-ref-ops", 1, "typechecker",
       "Reference instructions (`ref.null ht` `0xD0`, `ref.is_null` `0xD1`, `ref.func x` `0xD2`) decoder & `C.refs` typechecker",
       ["s1-c20-reftype-valtype", "s1-c20-elem-func-declarations"],
       "pub fn typecheck_c20_ref_instr(declared_refs: &[bool], stack: &mut C20TypeStack, op: C20RefOp) -> bool",
       "⊤", "MatchesSpecTypecheckRefInstr declared_refs.now stack.old stack.new op result"),
    nb("s1-c20-instr-typed-select", 1, "typechecker",
       "Typed `select (result t*)` (`0x1C` single-type vector `[t]`) & untyped numeric/vector `select` (`0x1B`) validator",
       ["s1-c20-reftype-valtype"],
       "pub fn typecheck_c20_select_op(stack: &mut C20TypeStack, annotated_ty: Option<C20ValType>) -> bool",
       "⊤", "MatchesSpecTypecheckSelect stack.old stack.new annotated_ty result"),
    nb("s1-c20-instr-table-bulk", 1, "typechecker",
       "`0xFC 12..17` (`table.init`, `elem.drop`, `table.copy`, `table.grow`, `table.size`, `table.fill`) & `table.get/set` validator",
       ["s1-c20-multitable-section", "s1-c20-elem-eight-encodings"],
       "pub fn typecheck_c20_table_op(tables: &[C20TableType], elems: &[C20ElemSeg], stack: &mut C20TypeStack, op: C20TableOp) -> bool",
       "⊤", "MatchesSpecTypecheckTableOp tables.now elems.now stack.old stack.new op result"),
    nb("s1-c20-instr-mem-bulk", 1, "typechecker",
       "`0xFC 8..11` (`memory.init`, `data.drop`, `memory.copy`, `memory.fill`) decoder & `DataCount` presence gate",
       ["s1-c20-datacount-section", "s1-c20-data-active-passive"],
       "pub fn typecheck_c20_mem_bulk_op(has_mem: bool, datacount: Option<u32>, stack: &mut C20TypeStack, op: C20MemBulkOp) -> bool",
       "⊤", "MatchesSpecTypecheckMemBulk has_mem datacount stack.old stack.new op result"),
    nb("s1-c20-instr-trunc-sat", 1, "typechecker",
       "`0xFC 0..7` saturating float-to-int conversions (`i32/i64.trunc_sat_f32/f64_s/u`) decoder & typechecker",
       ["s1-leb128-u32"],
       "pub fn decode_and_typecheck_c20_trunc_sat(subop: u32, stack: &mut C20TypeStack) -> bool",
       "subop < 8", "MatchesSpecTypecheckTruncSat subop stack.old stack.new result"),
    nb("s1-c20-instr-sign-extend", 1, "typechecker",
       "`0xC0..0xC4` in-register sign-extension opcodes (`i32.extend8/16_s`, `i64.extend8/16/32_s`) decoder & typechecker",
       ["s1-cursor-bounds"],
       "pub fn typecheck_c20_sign_extend_op(opcode: u8, stack: &mut C20TypeStack) -> bool",
       "0xC0 ≤ opcode × opcode ≤ 0xC4", "MatchesSpecTypecheckSignExt opcode stack.old stack.new result"),
    nb("s1-c20-simd-236-opcode-decoder", 1, "sections",
       "Full 236-opcode `0xFD u32` fixed-width `v128` SIMD immediate, lane-index, `MemArg` & `shuffle[16]` binary decoder",
       ["s1-leb128-u32", "s1-memarg-decoder"],
       "pub fn decode_c20_fd_simd_236(bytes: &[u8], pos: usize, end: usize) -> Option<(C20SimdInstr, usize)>",
       "pos ≤ end × end ≤ length bytes.now", "MatchesW3C236SimdBinaryDecoder bytes.now pos end result"),
    nb("s1-c20-simd-lane-bounds-typecheck", 1, "typechecker",
       "Static lane-index bounds (`< 16/8/4/2`), natural alignment (`<= 2^align`) & `simd_type_sig` checker for all 236 `SimdInstr`",
       ["s1-c20-simd-236-opcode-decoder", "s1-c20-reftype-valtype"],
       "pub fn typecheck_c20_simd_236(has_mem: bool, stack: &mut C20TypeStack, ins: &C20SimdInstr) -> bool",
       "⊤", "MatchesSpecSimdTypeSig236 has_mem stack.old stack.new ins.now result"),
    nb("s1-c20-full-module-validator", 1, "typechecker",
       "End-to-end 12-section W3C Core 2.0 binary decoder & validator inhabiting `Stage1Core20FullValidatorSocket`",
       ["s1-c20-blocktype-typeidx", "s1-c20-start-section", "s1-c20-instr-ref-ops", "s1-c20-instr-typed-select",
        "s1-c20-instr-table-bulk", "s1-c20-instr-mem-bulk", "s1-c20-instr-trunc-sat", "s1-c20-simd-lane-bounds-typecheck"],
       "pub fn validate_c20_full_module(cfg: EngineConfig, raw: &[u8]) -> Result<C20Module, DecodeErr>",
       "⊤", "IsOk result → (validate_module_cfg (to_spec_cfg cfg) (to_spec_c20_mod (unwrap result)) ≡ true) × (validate_datacount (to_spec_c20_mod (unwrap result)) ≡ true)"),

    # STAGE 2 (+24)
    nb("s2-c20-sign-extend-eval", 2, "numeric-int",
       "Deterministic `i32.extend8/16_s` & `i64.extend8/16/32_s` in-register sign-extension semantics",
       ["s1-c20-instr-sign-extend"],
       "pub fn eval_c20_sign_ext_val(op: u8, v: C20Val) -> Option<C20Val>",
       "0xC0 ≤ op × op ≤ 0xC4", "MatchesSpecEvalSignExt op v result"),
    nb("s2-c20-f32-f64-rounding-ops", 2, "numeric-float",
       "IEEE-754 `f32`/`f64` `ceil`, `floor`, `trunc`, `nearest` (ties-to-even) & `sqrt` with deterministic canonical NaN",
       ["s2-f32-canon-nan", "s2-f64-canon-nan"],
       "pub fn eval_c20_float_rounding_unop(is_f64: bool, op: u8, bits: u64) -> u64",
       "op < 5", "MatchesSpecFloatRoundingUnop is_f64 op bits result"),
    nb("s2-c20-f32-f64-copysign-minmax", 2, "numeric-float",
       "IEEE-754 `f32`/`f64` `min`, `max` (`-0.0 < +0.0`, canonical NaN propagation) & bitwise `copysign`",
       ["s2-f32-canon-nan", "s2-f64-canon-nan"],
       "pub fn eval_c20_float_minmax_copysign(is_f64: bool, op: u8, a: u64, b: u64) -> u64",
       "op < 3", "MatchesSpecFloatMinMaxCopysign is_f64 op a b result"),
    nb("s2-c20-float-int-trap-convs", 2, "numeric-float",
       "Trapping `i32/i64.trunc_f32/f64_s/u` (`InvalidConversionToInteger` on NaN, `IntegerOverflow` out of bounds)",
       ["s2-f32-canon-nan", "s2-f64-canon-nan"],
       "pub fn eval_c20_trapping_float_to_int(kind: u8, bits: u64) -> Result<u64, TrapCode>",
       "kind < 8", "MatchesSpecTrappingFloatToInt kind bits result"),
    nb("s2-c20-trunc-sat-eval", 2, "numeric-float",
       "Non-trapping saturating `0xFC 0..7` `i32/i64.trunc_sat_f32/f64_s/u` semantics (`0` on NaN, clamped extremes)",
       ["s1-c20-instr-trunc-sat", "s2-c20-float-int-trap-convs"],
       "pub fn eval_c20_trunc_sat_op(subop: u32, bits: u64) -> u64",
       "subop < 8", "MatchesSpecEvalTruncSat subop bits result"),
    nb("s2-c20-demote-promote-reinterpret", 2, "numeric-float",
       "`f32.demote_f64`, `f64.promote_f32`, `f32/f64.convert_i32/i64_s/u` & lossless `reinterpret` bitcasts",
       ["s2-f32-canon-nan", "s2-f64-canon-nan"],
       "pub fn eval_c20_float_demote_promote_reinterp(kind: u8, bits: u64) -> u64",
       "kind < 14", "MatchesSpecFloatDemotePromoteReinterp kind bits result"),
    nb("s2-c20-multivalue-block-frames", 2, "control-calls",
       "Multi-value `[t1*] -> [t2*]` `block`/`loop`/`if` parameter consumption & label-arity stack unwinding",
       ["s1-c20-blocktype-typeidx", "s2-fuel-meter"],
       "pub fn unwind_c20_multivalue_label(vstack: &mut Vec<C20Val>, base_height: usize, arity: usize) -> bool",
       "arity ≤ length vstack.old", "MatchesSpecMultiValueLabelUnwind vstack.old vstack.new base_height arity result"),
    nb("s2-c20-br-table-multivalue", 2, "control-calls",
       "Multi-value `br_table` default-clamped target selection & uniform multi-result label stack transfer",
       ["s2-c20-multivalue-block-frames"],
       "pub fn select_and_unwind_c20_br_table(targets: &[u32], default_lbl: u32, idx: u32) -> u32",
       "⊤", "MatchesSpecBrTableTarget targets.now default_lbl idx result"),
    nb("s2-c20-typed-select-ref-v128", 2, "control-calls",
       "Typed `select (result t*)` & untyped `select` across `i32`, `i64`, `f32`, `f64`, `v128`, `funcref`, `externref`",
       ["s1-c20-instr-typed-select"],
       "pub fn eval_c20_typed_select_val(v1: C20Val, v2: C20Val, cond: u32) -> C20Val",
       "⊤", "result ≡ (if cond ≠ 0 then v1 else v2)"),
    nb("s2-c20-ref-null-is-null-func", 2, "control-calls",
       "`ref.null`, `ref.is_null`, and `ref.func` evaluation over `Option<u32>` `funcref` & `externref`",
       ["s1-c20-instr-ref-ops"],
       "pub fn eval_c20_is_null_ref(v: C20Val) -> Option<u32>",
       "⊤", "MatchesSpecRefIsNull v result"),
    nb("s2-c20-multitable-get-set-size", 2, "control-calls",
       "Multi-table `table.get`, `table.set` & `table.size` with deterministic `OutOfBoundsTableAccess` trap",
       ["s1-c20-instr-table-bulk", "s2-c20-ref-null-is-null-func"],
       "pub fn exec_c20_table_get_or_set(tbl: &mut C20TableInst, idx: u32, set_val: Option<C20Ref>) -> Result<Option<C20Ref>, TrapCode>",
       "⊤", "MatchesSpecTableGetSet tbl.old tbl.new idx set_val result"),
    nb("s2-c20-table-grow-fill", 2, "control-calls",
       "`table.grow` (returning `-1i32` on `Limits.max` overflow) & `table.fill` left-to-right semantics",
       ["s2-c20-multitable-get-set-size"],
       "pub fn exec_c20_table_grow_or_fill(tbl: &mut C20TableInst, init_ref: C20Ref, delta_or_len: u32, dst_opt: Option<u32>) -> Result<i32, TrapCode>",
       "⊤", "MatchesSpecTableGrowAndFill tbl.old tbl.new init_ref delta_or_len dst_opt result"),
    nb("s2-c20-table-copy-overlap", 2, "control-calls",
       "Same-table & cross-table `table.copy (dst_tbl, src_tbl)` overlapping directional copy & OOB trap",
       ["s2-c20-multitable-get-set-size"],
       "pub fn exec_c20_table_copy_range(tables: &mut [C20TableInst], dst_t: usize, src_t: usize, d: u32, s: u32, n: u32) -> Result<(), TrapCode>",
       "dst_t < length tables.old × src_t < length tables.old", "MatchesSpecTableCopy tables.old tables.new dst_t src_t d s n result"),
    nb("s2-c20-table-init-elem-drop", 2, "control-calls",
       "Passive element `table.init (table_idx, elem_idx)` & idempotent `elem.drop` segment zeroing",
       ["s2-c20-multitable-get-set-size", "s1-c20-elem-eight-encodings"],
       "pub fn exec_c20_table_init_from_elem(tbl: &mut C20TableInst, seg: &[C20Ref], d: u32, s: u32, n: u32) -> Result<(), TrapCode>",
       "⊤", "MatchesSpecTableInit tbl.old tbl.new seg.now d s n result"),
    nb("s2-c20-multitable-call-indirect", 2, "control-calls",
       "Multi-table `call_indirect (table_idx, type_idx)` null-ref (`UninitializedElement`) & cross-module `FuncType` check",
       ["s2-c20-multitable-get-set-size", "s1-c20-multivalue-functype"],
       "pub fn resolve_c20_multitable_call_indirect(tbl: &C20TableInst, funcs: &[C20FuncInst], idx: u32, expected: &C20FuncType) -> Result<usize, TrapCode>",
       "⊤", "MatchesSpecMultiTableCallIndirect tbl.now funcs.now idx expected.now result"),
    nb("s2-c20-memory-copy-fill", 2, "memory-sfi",
       "Overlapping `memory.copy` (`memmove` directionality) & `memory.fill` with `u64` non-wrapping bounds check",
       ["s1-c20-instr-mem-bulk", "s2-mem-ea-guard"],
       "pub fn exec_c20_memory_copy_or_fill(mem: &mut [u8], dst: u32, src_or_byte: u32, len: u32, is_copy: bool) -> Result<(), TrapCode>",
       "⊤", "MatchesSpecMemoryCopyFill mem.old mem.new dst src_or_byte len is_copy result"),
    nb("s2-c20-memory-init-data-drop", 2, "memory-sfi",
       "Passive data `memory.init` & idempotent `data.drop` zeroing with W3C `n == 0` end-of-segment OOB check",
       ["s2-c20-memory-copy-fill", "s1-c20-data-active-passive"],
       "pub fn exec_c20_memory_init_from_data(mem: &mut [u8], seg: &[u8], d: u32, s: u32, n: u32) -> Result<(), TrapCode>",
       "⊤", "MatchesSpecMemoryInit mem.old mem.new seg.now d s n result"),
    nb("s2-c20-two-phase-import-match", 2, "instantiation",
       "W3C Core 2.0 `Import` extern-type subtyping (`Limits` inclusion, `TableType`/`GlobalType` exactness, structural `FuncType`)",
       ["s1-c20-import-table-global-mem", "s1-c20-full-module-validator"],
       "pub fn check_c20_extern_import_match(store: &Core20Store, m: &C20Module, imp: &C20Import, ext: C20ExternVal) -> bool",
       "⊤", "MatchesW3CImportExternSubtyping store.now m.now imp.now ext result"),
    nb("s2-c20-two-phase-link-start", 2, "instantiation",
       "Two-phase W3C Core 2.0 instantiation (atomic active-segment bounds check before store mutation + Section 8 `Start`) inhabiting `Stage2Core20TwoPhaseLinkSocket`",
       ["s2-c20-two-phase-import-match", "s2-c20-table-init-elem-drop", "s2-c20-memory-init-data-drop"],
       "pub fn instantiate_c20_two_phase(store: &mut Core20Store, m: C20Module, imports: &[C20ExternVal], fuel: u64) -> Result<usize, C20LinkErr>",
       "validate_module (to_spec_c20_mod m) ≡ true", "MatchesSpecInstantiateModuleTwoPhase store.old store.new m imports.now fuel result"),
    nb("s2-c20-simd-mem-lane-transforms", 2, "memory-sfi",
       "SFI-checked `v128.load{8x8,16x4,32x2}_{s,u}`, `load{8,16,32,64}_splat`, `load{32,64}_zero` & `load/store{8,16,32,64}_lane`",
       ["s1-c20-simd-lane-bounds-typecheck", "s2-mem-ea-guard"],
       "pub fn exec_c20_simd_mem_transform(mem: &mut [u8], ins: &C20SimdInstr, base: u32, v: [u8; 16]) -> Result<Option<[u8; 16]>, TrapCode>",
       "⊤", "MatchesSpecSimdMemTransform mem.old mem.new ins.now base v result"),
    nb("s2-c20-simd-int-narrow-widening", 2, "numeric-int",
       "Complete 236-set SIMD integer `narrow`, `extmul_low/high`, `extadd_pairwise`, `dot`, `q15mulr_sat_s`, `avgr_u`, `popcnt`",
       ["s1-c20-simd-lane-bounds-typecheck"],
       "pub fn eval_c20_simd_int_op(ins: &C20SimdInstr, a: [u8; 16], b: [u8; 16]) -> [u8; 16]",
       "⊤", "MatchesSpecSimdBinaryOrUnaryInt ins.now a b result"),
    nb("s2-c20-simd-float-lanes-canon", 2, "numeric-float",
       "`f32x4` & `f64x2` unary, binary, relational, rounding & `pmin`/`pmax` evaluation with per-lane canonical NaN",
       ["s1-c20-simd-lane-bounds-typecheck", "s2-c20-f32-f64-rounding-ops", "s2-c20-f32-f64-copysign-minmax"],
       "pub fn eval_c20_simd_float_op(ins: &C20SimdInstr, a: [u8; 16], b: [u8; 16]) -> [u8; 16]",
       "⊤", "MatchesSpecSimdFloatLanesCanon ins.now a b result"),
    nb("s2-c20-simd-float-int-demote-promote", 2, "numeric-float",
       "`trunc_sat_f32x4_{s,u}`, `trunc_sat_f64x2_{s,u}_zero`, `convert_low_i32x4_{s,u}`, `demote_f64x2_zero`, `promote_low_f32x4` inhabiting `Stage2Core20Simd236Socket`",
       ["s2-c20-simd-int-narrow-widening", "s2-c20-simd-float-lanes-canon", "s2-c20-trunc-sat-eval"],
       "pub fn eval_c20_simd_conversion_op(ins: &C20SimdInstr, a: [u8; 16]) -> [u8; 16]",
       "⊤", "MatchesSpecSimdUnaryV128 ins.now a result"),
    nb("s2-c20-cabi-store-multimodule", 2, "c-abi",
       "Multi-module `WasmStore` C-ABI (`store_instantiate`, `export_func`, `call_multi` across `v128`, refs & multi-value)",
       ["s2-c20-two-phase-link-start", "s2-c20-simd-float-int-demote-promote", "s2-cabi-call-metered"],
       "pub fn cabi_c20_exec_multi_export(store_handle: u64, inst_handle: u64, name: &[u8], args: &[C20Val], fuel: u64) -> C20ExecReceipt",
       "⊤", "MatchesSpecCore20MultiModuleExec store_handle inst_handle name.now args.now fuel result"),

    # STAGE 3 (+30)
    nb("s3-c20-x86-enc-sse-scalar-fp", 3, "x86-encoder",
       "SSE/SSE2/SSE4.1 scalar float encoder (`addss/sd`, `subss/sd`, `mulss/sd`, `divss/sd`, `sqrtss/sd`, `roundss/sd`, `ucomiss/sd`) decoded on `X86`",
       ["s3-x86-reg-modrm"],
       "pub fn emit_c20_sse_scalar_fp(buf: &mut Vec<u8>, is_f64: bool, opcode: u8, dst_xmm: u8, src_xmm: u8)",
       "dst_xmm < 16 × src_xmm < 16", "DecodesUniversalX86SseScalarFp is_f64 opcode dst_xmm src_xmm (added_bytes buf.old buf.new)"),
    nb("s3-c20-x86-enc-sse-cvtsi-cvtt", 3, "x86-encoder",
       "SSE2 float<->int conversion & GPR<->XMM transfer encoder (`cvtsi2ss/sd`, `cvttss2si`, `cvttsd2si`, `cvtss2sd`, `cvtsd2ss`, `movd/movq`) on `X86`",
       ["s3-x86-reg-modrm"],
       "pub fn emit_c20_sse_float_int_cvt(buf: &mut Vec<u8>, kind: u8, reg_dst: u8, reg_src: u8)",
       "reg_dst < 16 × reg_src < 16", "DecodesUniversalX86SseConvert kind reg_dst reg_src (added_bytes buf.old buf.new)"),
    nb("s3-c20-x86-enc-xmm-mem-shuffle", 3, "x86-encoder",
       "128-bit XMM vector memory & shuffle encoder (`movdqu`, `pshufd`, `pshufb`, `pinsrb/w/d/q`, `pextrb/w/d/q`) on `X86.Syntax.Simd`",
       ["s3-x86-reg-modrm", "s3-x86-enc-sfi-sib"],
       "pub fn emit_c20_xmm_mem_and_shuffle(buf: &mut Vec<u8>, op: u8, xmm_a: u8, xmm_b: u8, imm8: u8)",
       "xmm_a < 16 × xmm_b < 16", "DecodesUniversalX86SimdMoveOrShuffle op xmm_a xmm_b imm8 (added_bytes buf.old buf.new)"),
    nb("s3-c20-x86-enc-xmm-int-packed", 3, "x86-encoder",
       "128-bit XMM packed integer ALU, saturating, min/max, shift & `pmovmskb` encoder on `X86.Syntax.Simd.SimdInt`",
       ["s3-x86-reg-modrm"],
       "pub fn emit_c20_xmm_packed_int(buf: &mut Vec<u8>, prefix_66_0f38: bool, opcode: u8, dst_xmm: u8, src_xmm: u8)",
       "dst_xmm < 16 × src_xmm < 16", "DecodesUniversalX86SimdInt prefix_66_0f38 opcode dst_xmm src_xmm (added_bytes buf.old buf.new)"),
    nb("s3-c20-x86-enc-xmm-fp-packed", 3, "x86-encoder",
       "128-bit XMM packed `ps`/`pd` arithmetic, `roundps/pd`, `cmpps/pd` & `cvttps2dq` encoder on `X86.Syntax.Simd.{SimdFloat,SimdCompare,SimdConvert}`",
       ["s3-x86-reg-modrm"],
       "pub fn emit_c20_xmm_packed_float(buf: &mut Vec<u8>, is_pd: bool, opcode: u8, dst_xmm: u8, src_xmm: u8, imm: Option<u8>)",
       "dst_xmm < 16 × src_xmm < 16", "DecodesUniversalX86SimdFloat is_pd opcode dst_xmm src_xmm imm (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-sign-extend", 3, "wasm-x86-lowering",
       "Native `movsx` / `movsxd` lowering of `i32.extend8/16_s` & `i64.extend8/16/32_s` simulated on `ExecutesOnModel`",
       ["s3-x86-enc-extend-cwd", "s3-scratch-vstack-ops", "s2-c20-sign-extend-eval"],
       "pub fn lower_c20_sign_extend_chunk(buf: &mut Vec<u8>, op: u8)",
       "0xC0 ≤ op × op ≤ 0xC4", "SimulatesCore20SignExtendOnX86Model op (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-f32-arith-canon", 3, "wasm-x86-lowering",
       "`f32` `add/sub/mul/div/sqrt/abs/neg/copysign` + branchless `0x7FC00000` canonical NaN normalization on `ExecutesOnModel`",
       ["s3-c20-x86-enc-sse-scalar-fp", "s3-scratch-vstack-ops", "s2-f32-canon-nan"],
       "pub fn lower_c20_f32_arith_canon_chunk(buf: &mut Vec<u8>, op: u8)",
       "op < 8", "SimulatesCore20F32ArithCanonOnX86Model op (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-f64-arith-canon", 3, "wasm-x86-lowering",
       "`f64` `add/sub/mul/div/sqrt/abs/neg/copysign` + branchless `0x7FF8000000000000` canonical NaN normalization on `ExecutesOnModel`",
       ["s3-c20-x86-enc-sse-scalar-fp", "s3-scratch-vstack-ops", "s2-f64-canon-nan"],
       "pub fn lower_c20_f64_arith_canon_chunk(buf: &mut Vec<u8>, op: u8)",
       "op < 8", "SimulatesCore20F64ArithCanonOnX86Model op (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-float-rounding", 3, "wasm-x86-lowering",
       "SSE4.1 `roundss`/`roundsd` (`ceil`, `floor`, `trunc`, `nearest` ties-to-even) + canonical NaN lowering on `ExecutesOnModel`",
       ["s3-c20-x86-enc-sse-scalar-fp", "s2-c20-f32-f64-rounding-ops"],
       "pub fn lower_c20_float_rounding_chunk(buf: &mut Vec<u8>, is_f64: bool, mode_imm: u8)",
       "mode_imm < 4", "SimulatesCore20FloatRoundingOnX86Model is_f64 mode_imm (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-float-minmax-relop", 3, "wasm-x86-lowering",
       "IEEE-754 `-0.0`-aware `f32`/`f64` `min`/`max` & `ucomiss`/`ucomisd` `PF`-checked relational lowering on `ExecutesOnModel`",
       ["s3-c20-x86-enc-sse-scalar-fp", "s3-x86-enc-cmp-setcc", "s2-c20-f32-f64-copysign-minmax"],
       "pub fn lower_c20_float_minmax_or_relop(buf: &mut Vec<u8>, is_f64: bool, kind: u8)",
       "kind < 8", "SimulatesCore20FloatMinMaxRelopOnX86Model is_f64 kind (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-float-trunc-trap", 3, "wasm-x86-lowering",
       "Trapping `i32/i64.trunc_f32/f64_s/u` lowering (`cvttss2si`/`cvttsd2si` indefinite sentinel -> `TrapCode` `4`/`5`) on `ExecutesOnModel`",
       ["s3-c20-x86-enc-sse-cvtsi-cvtt", "s2-c20-float-int-trap-convs"],
       "pub fn lower_c20_trapping_float_trunc_chunk(buf: &mut Vec<u8>, kind: u8)",
       "kind < 8", "SimulatesCore20TrappingFloatTruncOnX86Model kind (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-trunc-sat", 3, "wasm-x86-lowering",
       "Non-trapping saturating `0xFC 0..7` `trunc_sat` XMM NaN-zeroing & bound-clamping lowering on `ExecutesOnModel`",
       ["s3-c20-x86-enc-sse-cvtsi-cvtt", "s2-c20-trunc-sat-eval"],
       "pub fn lower_c20_trunc_sat_chunk(buf: &mut Vec<u8>, subop: u32)",
       "subop < 8", "SimulatesCore20TruncSatOnX86Model subop (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-float-conv-reinterp", 3, "wasm-x86-lowering",
       "`convert_i32/i64_{s,u}` (including split-half `u64`), `demote_f64`, `promote_f32` & zero-cost `reinterpret` on `ExecutesOnModel`",
       ["s3-c20-x86-enc-sse-cvtsi-cvtt", "s2-c20-demote-promote-reinterpret"],
       "pub fn lower_c20_float_int_conv_reinterp_chunk(buf: &mut Vec<u8>, kind: u8)",
       "kind < 14", "SimulatesCore20FloatConvReinterpOnX86Model kind (added_bytes buf.old buf.new)"),
    nb("s3-c20-scratch-16b-v128-slots", 3, "sfi-abi",
       "Mixed 8-byte scalar/ref & 16-byte `v128` virtual-stack (`Rsi`) & local-frame (`R12`) slot invariant over `scratch_base`",
       ["s3-abi-vmctx-layout", "s3-scratch-vstack-ops"],
       "pub fn compute_c20_frame_slot_offsets(param_and_local_types: &[C20ValType]) -> (Vec<u32>, u32)",
       "⊤", "DisjointAlignedScalarAndV128FrameSlots param_and_local_types.now result"),
    nb("s3-c20-lower-multivalue-blocks", 3, "wasm-x86-lowering",
       "Arbitrary `[t1*] -> [t2*]` multi-value `block`/`loop`/`if`/`else` stack-shuffle & `rel32` relocation lowering on `ExecutesOnModel`",
       ["s3-c20-scratch-16b-v128-slots", "s3-reloc-label-patcher", "s2-c20-multivalue-block-frames"],
       "pub fn lower_c20_multivalue_label_unwind(buf: &mut Vec<u8>, dst_off_bytes: u32, arity_words: u32)",
       "⊤", "SimulatesCore20MultiValueUnwindOnX86Model dst_off_bytes arity_words (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-br-table-jumptable", 3, "wasm-x86-lowering",
       "Bounds-clamped native `rel32` dispatch lowering of multi-value `br_table` simulated on `ExecutesOnModel`",
       ["s3-c20-lower-multivalue-blocks", "s2-c20-br-table-multivalue"],
       "pub fn lower_c20_multivalue_br_table_dispatch(buf: &mut Vec<u8>, num_targets: u32)",
       "⊤", "SimulatesCore20BrTableDispatchOnX86Model num_targets (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-typed-select-128", 3, "wasm-x86-lowering",
       "Branchless `cmovz` (64-bit scalar/ref) & 2-word `v128` typed `select (result t*)` lowering on `ExecutesOnModel`",
       ["s3-c20-scratch-16b-v128-slots", "s2-c20-typed-select-ref-v128"],
       "pub fn lower_c20_typed_select_chunk(buf: &mut Vec<u8>, is_v128: bool)",
       "⊤", "SimulatesCore20TypedSelectOnX86Model is_v128 (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-multivalue-call-ret", 3, "wasm-x86-lowering",
       "Intra-module multi-result `call` & multi-slot exit marshalling (`decode_jit_exit_values`) on `ExecutesOnModel`",
       ["s3-c20-scratch-16b-v128-slots", "s3-cabi-call-jit-metered"],
       "pub fn lower_c20_multivalue_return_marshal(buf: &mut Vec<u8>, result_words: u32)",
       "⊤", "SimulatesCore20MultiResultExitOnX86Model result_words (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-ref-ops", 3, "wasm-x86-lowering",
       "Tagged 64-bit `funcref`/`externref` (`u64::MAX` null sentinel) `ref.null`, `ref.is_null`, `ref.func` lowering on `ExecutesOnModel`",
       ["s3-x86-enc-mov", "s3-x86-enc-cmp-setcc", "s2-c20-ref-null-is-null-func"],
       "pub fn lower_c20_ref_op_chunk(buf: &mut Vec<u8>, kind: u8, func_addr: u32)",
       "kind < 3", "SimulatesCore20RefOpOnX86Model kind func_addr (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-hostcall-tables-imports", 3, "wasm-x86-lowering",
       "Callee-saved `JitExecCtx` (`[rbx+80]`) trampoline for `table.*`, `call_indirect (tbl, ty)` & cross-module imports",
       ["s3-abi-vmctx-layout", "s2-c20-multitable-call-indirect", "s2-c20-table-grow-fill", "s2-c20-table-copy-overlap"],
       "pub fn lower_c20_hostcall_trampoline(buf: &mut Vec<u8>, op_id: u32, arg_a: u64, arg_b: u64)",
       "⊤", "PreservesSysVAndReloadsMemRegsAcrossHostcall op_id arg_a arg_b (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-bulk-memory-sfi", 3, "wasm-x86-lowering",
       "Inline x86-64 SFI-checked `memory.copy` (bidirectional), `memory.fill` & `memory.init`/`data.drop` lowering on `ExecutesOnModel`",
       ["s3-sfi-bounds-lowering", "s2-c20-memory-copy-fill", "s2-c20-memory-init-data-drop"],
       "pub fn lower_c20_bulk_memory_sfi_chunk(buf: &mut Vec<u8>, is_copy: bool)",
       "⊤", "SimulatesCore20BulkMemorySfiOnX86Model is_copy (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-simd-vec-memory", 3, "wasm-x86-lowering",
       "SFI-guarded 128-bit `v128.load`/`store`, widening/splat/zero/lane loads & lane stores inhabiting `Stage3Core20VecMemoryModelSocket` (`X86.Insn.Simd.VecMemory`)",
       ["s3-c20-x86-enc-xmm-mem-shuffle", "s3-sfi-bounds-lowering", "s2-c20-simd-mem-lane-transforms"],
       "pub fn lower_c20_simd_vec_memory_sfi(buf: &mut Vec<u8>, ins: &C20SimdInstr)",
       "⊤", "InhabitsStage3Core20VecMemoryModelSocket ins.now (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-simd-int-lanes", 3, "wasm-x86-lowering",
       "Packed 8/16/32/64-bit integer ALU, saturating, min/max, `avgr_u`, `dot`, `extmul`, `narrow` inhabiting `Stage3Core20SimdIntModelSocket` (`X86.Insn.Simd.SimdInt`)",
       ["s3-c20-x86-enc-xmm-int-packed", "s2-c20-simd-int-narrow-widening"],
       "pub fn lower_c20_simd_int_lanes_chunk(buf: &mut Vec<u8>, ins: &C20SimdInstr)",
       "⊤", "InhabitsStage3Core20SimdIntModelSocket ins.now (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-simd-compare-bitmask", 3, "wasm-x86-lowering",
       "Packed `pcmpeq*`/`pcmpgt*` (signed-bias unsigned compare), `pmovmskb`, `any_true`/`all_true` inhabiting `Stage3Core20SimdCompareModelSocket` (`X86.Insn.Simd.SimdCompare`)",
       ["s3-c20-x86-enc-xmm-int-packed", "s2-c20-simd-int-narrow-widening"],
       "pub fn lower_c20_simd_compare_bitmask_chunk(buf: &mut Vec<u8>, ins: &C20SimdInstr)",
       "⊤", "InhabitsStage3Core20SimdCompareModelSocket ins.now (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-simd-shuffle-swizzle", 3, "wasm-x86-lowering",
       "`pshufb`-backed `i8x16.swizzle` (`>= 16 -> 0x80`), `i8x16.shuffle`, splats & lane access inhabiting `Stage3Core20SimdShuffleModelSocket` (`X86.Insn.Simd.SimdShuffle`)",
       ["s3-c20-x86-enc-xmm-mem-shuffle", "s2-c20-simd-int-narrow-widening"],
       "pub fn lower_c20_simd_shuffle_swizzle_chunk(buf: &mut Vec<u8>, ins: &C20SimdInstr)",
       "⊤", "InhabitsStage3Core20SimdShuffleModelSocket ins.now (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-simd-float-lanes", 3, "wasm-x86-lowering",
       "Packed `f32x4`/`f64x2` arithmetic, `roundps/pd`, IEEE `min/max`, `pmin/pmax` + lane canonical NaN inhabiting `Stage3Core20SimdFloatModelSocket` (`X86.Insn.Simd.SimdFloat`)",
       ["s3-c20-x86-enc-xmm-fp-packed", "s2-c20-simd-float-lanes-canon"],
       "pub fn lower_c20_simd_float_lanes_chunk(buf: &mut Vec<u8>, ins: &C20SimdInstr)",
       "⊤", "InhabitsStage3Core20SimdFloatModelSocket ins.now (added_bytes buf.old buf.new)"),
    nb("s3-c20-lower-simd-convert-lanes", 3, "wasm-x86-lowering",
       "Packed `trunc_sat_f32x4`, `trunc_sat_f64x2_zero`, `convert_low_i32x4`, `demote_f64x2_zero`, `promote_low_f32x4` inhabiting `Stage3Core20SimdConvertModelSocket` (`X86.Insn.Simd.SimdConvert`)",
       ["s3-c20-x86-enc-xmm-fp-packed", "s2-c20-simd-float-int-demote-promote"],
       "pub fn lower_c20_simd_convert_lanes_chunk(buf: &mut Vec<u8>, ins: &C20SimdInstr)",
       "⊤", "InhabitsStage3Core20SimdConvertModelSocket ins.now (added_bytes buf.old buf.new)"),
    nb("s3-c20-wx-linux-mm-runner", 3, "wx-runner",
       "Verified Linux `mmap(RW) -> copy -> mprotect(RX) -> call -> munmap` & 8 GiB `PROT_NONE` SFI arena lifecycle anchored to `X86User.Linux.Mm` (`Stage3LinuxWxRunnerSocket`)",
       ["s3-wx-mmap-mprotect", "s3-wx-native-trampoline"],
       "pub fn wx_audit_proc_maps_bytes(maps_bytes: &[u8], target_addr: u64) -> i32",
       "⊤", "(result ≡ 0) → ProcessAddressSpaceSatisfiesMmStateWxCleanAndTargetIsRx maps_bytes.now target_addr"),
    nb("s3-c20-compose-rung8-fast-jit", 3, "wasm-x86-lowering",
       "Compositional refinement proof unifying the `1,613`-cycle Rung-8 register-pinned Tier-0 JIT with proved `ExecutesOnModel` lowerings (`Stage3Rung8FastJitRefinementSocket`)",
       ["s3-jit-module-compiler", "s3-c20-lower-multivalue-call-ret"],
       "pub fn compose_c20_tier0_rung8_refinement(mod_ref: &VerifiedModule) -> Result<CompiledJitImage, DecodeErr>",
       "VerifiedWasmSpec.Validation.validate_module (to_spec_mod mod_ref.now) ≡ true",
       "IsOk result → InhabitsStage3Rung8FastJitRefinementSocket (to_spec_mod mod_ref.now) (unwrap result)"),
    nb("s3-c20-compose-whole-module-e2e", 3, "wx-runner",
       "Top-level whole-module Stage 1 -> Stage 2 -> Stage 3 `ExecutesOnModel` (`Theorem1 × Theorem2`) + `X86User.Linux.Mm` `W^X` composition (`Stage3WholeModuleEndToEndSocket`)",
       ["s1-c20-full-module-validator", "s2-c20-two-phase-link-start", "s3-c20-lower-simd-vec-memory",
        "s3-c20-lower-simd-int-lanes", "s3-c20-lower-simd-float-lanes", "s3-c20-lower-simd-convert-lanes",
        "s3-c20-wx-linux-mm-runner", "s3-c20-compose-rung8-fast-jit"],
       "pub fn compile_and_verify_c20_whole_module(m: &C20Module) -> Result<CompiledJitImage, DecodeErr>",
       "VerifiedWasmSpec.Validation.validate_module (to_spec_c20_mod m.now) ≡ true",
       "IsOk result → InhabitsStage3WholeModuleEndToEndSocket (to_spec_c20_mod m.now) (unwrap result)"),

    # STAGE 4 (+16: 10 SIMD + 6 Ratchets)
    nb("s4-c20-simd-i8x16-popcnt-lut", 4, "v128-simd",
       "Nibble-LUT `pshufb` `i8x16.popcnt` equivalence proof against per-byte bit-sum specification",
       ["s3-c20-lower-simd-shuffle-swizzle", "s4-simd-i8x16-shifts"],
       "pub fn eval_c20_i8x16_popcnt_lut(a: [u8; 16]) -> [u8; 16]",
       "⊤", "MatchesW3CI8x16Popcnt a result"),
    nb("s4-c20-simd-i16x8-q15mulr-sat", 4, "v128-simd",
       "Fixed-point `((a * b + 0x4000) >> 15)` `i16x8.q15mulr_sat_s` (`-32768 * -32768 -> +32767` corner) proof",
       ["s3-c20-lower-simd-int-lanes", "s4-simd-i16x8-arith-sat"],
       "pub fn eval_c20_i16x8_q15mulr_sat_s(a: [i16; 8], b: [i16; 8]) -> [i16; 8]",
       "⊤", "MatchesW3CI16x8Q15MulrSatS a b result"),
    nb("s4-c20-simd-i64x2-extmul-cmp", 4, "v128-simd",
       "64-bit `i64x2.extmul_low/high_i32x4_{s,u}`, `i64x2.abs` & `i64x2.{eq,ne,lt_s,gt_s,le_s,ge_s}` proof",
       ["s3-c20-lower-simd-int-lanes", "s3-c20-lower-simd-compare-bitmask"],
       "pub fn eval_c20_i64x2_extmul_s(a: [i32; 4], b: [i32; 4], high: bool) -> [i64; 2]",
       "⊤", "MatchesW3CI64x2ExtmulI32x4S a b high result"),
    nb("s4-c20-simd-narrow-signed-unsigned", 4, "v128-simd",
       "`packsswb`/`packuswb`/`packssdw`/`packusdw` equivalence to `i8x16.narrow_i16x8_{s,u}` & `i16x8.narrow_i32x4_{s,u}`",
       ["s3-c20-lower-simd-int-lanes"],
       "pub fn eval_c20_i8x16_narrow_i16x8(a: [i16; 8], b: [i16; 8], signed: bool) -> [u8; 16]",
       "⊤", "MatchesW3CI8x16NarrowI16x8 a b signed result"),
    nb("s4-c20-simd-extadd-pairwise", 4, "v128-simd",
       "Pairwise widening `i16x8.extadd_pairwise_i8x16_{s,u}` & `i32x4.extadd_pairwise_i16x8_{s,u}` proof",
       ["s3-c20-lower-simd-int-lanes", "s4-simd-i16x8-extmul-extadd"],
       "pub fn eval_c20_i32x4_extadd_pairwise_i16x8(a: [u8; 16], signed: bool) -> [i32; 4]",
       "⊤", "MatchesW3CI32x4ExtaddPairwiseI16x8 a signed result"),
    nb("s4-c20-simd-trunc-sat-f64x2-zero", 4, "v128-simd",
       "Upper-64-bit zeroing & signed/unsigned clamping proof for `i32x4.trunc_sat_f64x2_{s,u}_zero`",
       ["s3-c20-lower-simd-convert-lanes", "s4-simd-float-int-lanes"],
       "pub fn eval_c20_i32x4_trunc_sat_f64x2_zero(a: [u64; 2], signed: bool) -> [u32; 4]",
       "⊤", "MatchesW3CI32x4TruncSatF64x2Zero a signed result"),
    nb("s4-c20-simd-demote-promote-canon", 4, "v128-simd",
       "`f32x4.demote_f64x2_zero` & `f64x2.promote_low_f32x4` canonical NaN & upper-zero preservation proof",
       ["s3-c20-lower-simd-convert-lanes"],
       "pub fn eval_c20_f32x4_demote_f64x2_zero(a: [u64; 2]) -> [u32; 4]",
       "⊤", "MatchesW3CF32x4DemoteF64x2Zero a result"),
    nb("s4-c20-simd-pmin-pmax-bitselect", 4, "v128-simd",
       "Exact pseudo-min/max (`b < a ? b : a` vs IEEE `-0.0`/NaN) & bitwise ternary `v128.bitselect` proof",
       ["s3-c20-lower-simd-float-lanes", "s4-simd-v128-bitwise"],
       "pub fn eval_c20_f32x4_pmin_pmax(a: [u32; 4], b: [u32; 4], is_pmax: bool) -> [u32; 4]",
       "⊤", "MatchesW3CF32x4PminPmax a b is_pmax result"),
    nb("s4-c20-simd-lane-load-store-sfi", 4, "v128-simd",
       "Byte-exact SFI containment & unmodified-lane preservation for `v128.load/store{8,16,32,64}_lane`",
       ["s3-c20-lower-simd-vec-memory"],
       "pub fn exec_c20_v128_load_lane_sfi(mem: &[u8], ea: usize, width_bytes: u8, lane: u8, prev: [u8; 16]) -> Result<[u8; 16], TrapCode>",
       "lane * width_bytes < 16", "MatchesW3CV128LoadLaneSfi mem.now ea width_bytes lane prev result"),
    nb("s4-c20-simd-all-236-completeness", 4, "v128-simd",
       "Exhaustive 236-constructor `SimdInstr` total dispatch & stack-type preservation witness on `ExecutesOnModel`",
       ["s4-c20-simd-i8x16-popcnt-lut", "s4-c20-simd-i16x8-q15mulr-sat", "s4-c20-simd-i64x2-extmul-cmp",
        "s4-c20-simd-narrow-signed-unsigned", "s4-c20-simd-extadd-pairwise", "s4-c20-simd-trunc-sat-f64x2-zero",
        "s4-c20-simd-demote-promote-canon", "s4-c20-simd-lane-load-store-sfi"],
       "pub fn verify_c20_all_236_simd_opcodes_total(ins: &C20SimdInstr) -> bool",
       "⊤", "(result ≡ true) × TotalSimd236LoweringWitness ins.now"),
    nb("s4-c20-ratchet-xmm-reg-alloc", 4, "speed-ratchet",
       "XMM0–XMM15 Linear-Scan Vector Register Pinning Ratchet (eliminating 16-byte `scratch_base` `v128` spills on `simd_v128_kernel`)",
       ["s3-c20-compose-whole-module-e2e", "s4-c20-simd-all-236-completeness"],
       "pub fn compile_c20_xmm_reg_pinned_jit(m: &C20Module) -> Result<CompiledJitImage, DecodeErr>",
       "VerifiedWasmSpec.Validation.validate_module (to_spec_c20_mod m.now) ≡ true",
       "IsOk result → SatisfiesTheorems1And2OnX86Model (to_spec_c20_mod m.now) (unwrap result)",
       ratchet={"metric": "simd_v128_kernel_cycles", "secondary_metric": "cg_universal_score", "direction": "minimize", "min_improvement_bps": 200, "replaces": "s3-c20-compose-whole-module-e2e"}),
    nb("s4-c20-ratchet-avx2-vex-simd", 4, "speed-ratchet",
       "Non-Destructive 3-Operand AVX2 VEX `v128` Lowering Ratchet (eliminating `movdqa` copies on `simd_v128_kernel`)",
       ["s4-c20-ratchet-xmm-reg-alloc"],
       "pub fn compile_c20_avx2_vex_jit(m: &C20Module) -> Result<CompiledJitImage, DecodeErr>",
       "VerifiedWasmSpec.Validation.validate_module (to_spec_c20_mod m.now) ≡ true",
       "IsOk result → SatisfiesTheorems1And2OnX86Model (to_spec_c20_mod m.now) (unwrap result)",
       ratchet={"metric": "simd_v128_kernel_cycles", "secondary_metric": "cg_universal_score", "direction": "minimize", "min_improvement_bps": 200, "replaces": "s3-c20-compose-whole-module-e2e"}),
    nb("s4-c20-ratchet-sse41-float-pin", 4, "speed-ratchet",
       "XMM-Pinned `f32`/`f64` Hot-Loop & Exit-Only Canonical NaN Ratchet (`ieee754_float_kernel`)",
       ["s3-c20-lower-f32-arith-canon", "s3-c20-lower-f64-arith-canon", "s3-c20-compose-whole-module-e2e"],
       "pub fn compile_c20_sse41_float_pinned_jit(m: &C20Module) -> Result<CompiledJitImage, DecodeErr>",
       "VerifiedWasmSpec.Validation.validate_module (to_spec_c20_mod m.now) ≡ true",
       "IsOk result → SatisfiesTheorems1And2OnX86Model (to_spec_c20_mod m.now) (unwrap result)",
       ratchet={"metric": "ieee754_float_kernel_cycles", "secondary_metric": "cg_universal_score", "direction": "minimize", "min_improvement_bps": 200, "replaces": "s3-c20-compose-whole-module-e2e"}),
    nb("s4-c20-ratchet-zero-mask-8gib-sfi", 4, "speed-ratchet",
       "Zero-Branch 8 GiB `PROT_NONE` Hardware Guard-Page `[rdx + rax + disp32]` SFI Ratchet (`sfi_mem_streaming` & `v128.load/store`)",
       ["s3-c20-wx-linux-mm-runner", "s3-c20-lower-simd-vec-memory"],
       "pub fn compile_c20_guardpage_sfi_jit(m: &C20Module) -> Result<CompiledJitImage, DecodeErr>",
       "VerifiedWasmSpec.Validation.validate_module (to_spec_c20_mod m.now) ≡ true",
       "IsOk result → SatisfiesTheorems1And2OnX86Model (to_spec_c20_mod m.now) (unwrap result)",
       ratchet={"metric": "sfi_mem_streaming_cycles", "secondary_metric": "cg_universal_score", "direction": "minimize", "min_improvement_bps": 200, "replaces": "s3-c20-compose-whole-module-e2e"}),
    nb("s4-c20-ratchet-direct-br-table", 4, "speed-ratchet",
       "`O(1)` RIP-Relative Indexed Displacement Table Ratchet for `br_table` (`cfg_branch_sort` inner dispatch)",
       ["s3-c20-lower-br-table-jumptable", "s3-c20-compose-whole-module-e2e"],
       "pub fn compile_c20_rip_rel_jumptable_jit(m: &C20Module) -> Result<CompiledJitImage, DecodeErr>",
       "VerifiedWasmSpec.Validation.validate_module (to_spec_c20_mod m.now) ≡ true",
       "IsOk result → SatisfiesTheorems1And2OnX86Model (to_spec_c20_mod m.now) (unwrap result)",
       ratchet={"metric": "cfg_branch_sort_cycles", "secondary_metric": "cg_universal_score", "direction": "minimize", "min_improvement_bps": 200, "replaces": "s3-c20-compose-whole-module-e2e"}),
    nb("s4-c20-ratchet-inline-table-ic", 4, "speed-ratchet",
       "Monomorphic Inline Signature & Target Guard Cache Ratchet for Intra-Module `call_indirect` (`call_frames_recursion`)",
       ["s3-c20-lower-hostcall-tables-imports", "s3-c20-compose-whole-module-e2e"],
       "pub fn compile_c20_monomorphic_call_indirect_jit(m: &C20Module) -> Result<CompiledJitImage, DecodeErr>",
       "VerifiedWasmSpec.Validation.validate_module (to_spec_c20_mod m.now) ≡ true",
       "IsOk result → SatisfiesTheorems1And2OnX86Model (to_spec_c20_mod m.now) (unwrap result)",
       ratchet={"metric": "call_frames_recursion_cycles", "secondary_metric": "cg_universal_score", "direction": "minimize", "min_improvement_bps": 200, "replaces": "s3-c20-compose-whole-module-e2e"}),
]

assert len(NEW_EPOCH2_BRICKS) == 90, f"Expected 90 new bricks, got {len(NEW_EPOCH2_BRICKS)}"
all_bricks = existing_bricks + NEW_EPOCH2_BRICKS
assert len(all_bricks) == 270

by_id = {}
fn_names = {}
fn_re = re.compile(r"(?:\bfn\s+|^(?:int|uint32_t|int32_t|void)\s+)([A-Za-z0-9_]+)\s*(?:<[^>]+>)?\s*\(")
for item in all_bricks:
    bid = item["id"]
    assert bid not in by_id, f"Duplicate brick id: {bid}"
    assert len(item["dependencies"]) <= 8, f"{bid} has >8 deps: {len(item['dependencies'])}"
    by_id[bid] = item
    m_fn = fn_re.search(item["rattle_signature"].strip())
    assert m_fn, f"Could not parse fn name in {bid}: {item['rattle_signature']}"
    fn_name = m_fn.group(1)
    if item.get("spine_status") != "SPEED_RATCHET_TARGET" or bid.startswith("s4-c20-"):
        assert fn_name not in fn_names, f"Duplicate fn name `{fn_name}` between {fn_names[fn_name]} and {bid}"
        fn_names[fn_name] = bid

for item in all_bricks:
    for dep in item["dependencies"]:
        assert dep in by_id, f"{item['id']} references unknown dep {dep}"

depths = {}
visiting = set()
def depth_of(bid):
    if bid in depths:
        return depths[bid]
    assert bid not in visiting, f"Cycle at {bid}"
    visiting.add(bid)
    deps = by_id[bid]["dependencies"]
    d = 0 if not deps else 1 + max(depth_of(x) for x in deps)
    visiting.remove(bid)
    depths[bid] = d
    return d

used_by = {bid: [] for bid in by_id}
for bid, item in by_id.items():
    item["dag_depth"] = depth_of(bid)
    for dep in item["dependencies"]:
        used_by[dep].append(bid)

for bid, item in by_id.items():
    item["downstream_dependents"] = used_by[bid]
    item["downstream_count"] = len(used_by[bid])

def classify(b):
    st = str(b.get("status") or "")
    sp = str(b.get("spine_status") or "")
    if st in ("proved_day0", "proved_swarm") or (sp == "PROVED_RATTLE_ANTT" and st != "open_bounty"):
        return "proved"
    if sp == "SPEED_RATCHET_TARGET" or b.get("bounty_tier") == "speed_ratchet":
        return "ratchet"
    return "stub"

proved_total = sum(1 for b in all_bricks if classify(b) == "proved")
proved_day0 = sum(1 for b in all_bricks if b.get("status") == "proved_day0")
stubs_total = sum(1 for b in all_bricks if classify(b) == "stub")
ratchets_total = sum(1 for b in all_bricks if classify(b) == "ratchet")
open_total = stubs_total + ratchets_total

m["bricks"] = all_bricks
m["summary"] = {
    "total_bricks": len(all_bricks),
    "proved_day0_bricks": proved_day0,
    "proved_total_bricks": proved_total,
    "open_bounty_bricks": open_total,
    "max_dag_depth": max(depths.values()),
    "total_dependency_edges": sum(len(x["dependencies"]) for x in all_bricks),
    "layers": {
        "def_sealed_day0": len(all_bricks),
        "def_open_extension_lane": True,
        "impl_proved_day0": proved_day0,
        "impl_proved_total": proved_total,
        "impl_open_bounty": stubs_total,
        "optimise_open_socket_ratchets": proved_total,
        "optimise_open_arch_ratchets": ratchets_total,
        "optimise_total_open": proved_total + ratchets_total,
        "optimise_locked_until_impl": stubs_total,
    },
    "stages": {
        str(s): {
            "name": STAGE_NAMES[s],
            "total": sum(1 for x in all_bricks if x["stage"] == s),
            "proved_day0": sum(1 for x in all_bricks if x["stage"] == s and x["status"] == "proved_day0"),
            "proved_total": sum(1 for x in all_bricks if x["stage"] == s and classify(x) == "proved"),
            "open_bounty": sum(1 for x in all_bricks if x["stage"] == s and classify(x) in ("stub", "ratchet")),
        }
        for s in (1, 2, 3, 4)
    },
}
m["lifecycle_layers"]["layers"]["1_def"]["sealed_day0_count"] = len(all_bricks)
m["lifecycle_layers"]["layers"]["2_impl"]["proved_day0_count"] = proved_day0
m["lifecycle_layers"]["layers"]["2_impl"]["proved_total_count"] = proved_total
m["lifecycle_layers"]["layers"]["2_impl"]["open_impl_bounties"] = stubs_total
m["lifecycle_layers"]["layers"]["3_optimise"]["unlocked_socket_ratchets"] = proved_total
m["lifecycle_layers"]["layers"]["3_optimise"]["open_architectural_ratchets"] = ratchets_total
m["lifecycle_layers"]["layers"]["3_optimise"]["total_open_optimise_targets"] = proved_total + ratchets_total
m["lifecycle_layers"]["layers"]["3_optimise"]["locked_until_impl_count"] = stubs_total
m["swarm_mechanics"]["contract_only_sockets"]["hour1_parallel_unlocked_bricks"] = open_total
m["swarm_mechanics"]["ship_of_theseus_spine"]["proved_rattle_antt_bricks"] = proved_total
m["swarm_mechanics"]["ship_of_theseus_spine"]["unverified_stub_sockets"] = stubs_total
m["swarm_mechanics"]["ship_of_theseus_spine"]["speed_ratchet_targets"] = ratchets_total
m["swarm_mechanics"]["ship_of_theseus_spine"]["verified_binary_pct"] = round(100.0 * proved_total / len(all_bricks), 1)

manifest_path.write_text(json.dumps(m, indent=2) + "\n", encoding="utf-8")
print("Wrote 270-brick manifest:", json.dumps(m["summary"], indent=2))
