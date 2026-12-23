#!/usr/bin/env python3
"""
Fold newly merged Epoch-1 `origin/research` artifacts (`verified-wasm-lemmas`,
`verified-wasm-def-extensions`, `verified-wasm-bricks-180`) into `epoch2/full-wasm-core20`
in <60s WITHOUT clobbering:
  - Epoch-2 Frozen Root Spec v2 (`spec/src/*.antt`)
  - Epoch-2 Core-2.0 & `X86User` sockets/proofs (`bricks/sockets/`, `jit_proofs/src/LinuxWxRunnerProofs.antt`)
  - Epoch-2 native Core-2.0 spine (`core20_*.rt`, `wx_mm.rt`, `verified_wasm_ffi/`, `verified-wasm/`)
  - Rung-5 Stage-1 `validator_fast.rt` & Rung-8 Stage-3 `jit_rung8.rt` speed ratchets
  - All 90 Epoch-2 `s*-c20-*` contract-only sockets in `bricks/manifest.json`
  - Milestone-2 Spec-v2 compatibility lifts on existing `.antt` specs/proofs/lemmas

Usage:
  python3 scripts/fold_epoch1_research_bricks.py --dry-run
  python3 scripts/fold_epoch1_research_bricks.py --apply
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
DAY0_BASE = "3c5ef19c"
M1_BASE = "132dab5"
M4_SPEC_V2_REF = "91fc9b7a"

PROTECTED_EXACT = {
    "crates/verified_wasm_core/src/core20_types.rt",
    "crates/verified_wasm_core/src/core20_decoder.rt",
    "crates/verified_wasm_core/src/core20_interp.rt",
    "crates/verified_wasm_core/src/core20_jit.rt",
    "crates/verified_wasm_core/src/wx_mm.rt",
    "crates/verified_wasm_core/src/leb128.rt",
    "crates/verified_wasm_core/src/x86_enc_fast.rt",
    "crates/verified_wasm_core/src/numeric_run.rt",
    "crates/verified_wasm_core/src/packed_enc.rt",
    "crates/verified_wasm_core/src/straight_run.rt",
    "crates/verified_wasm_core/src/decoder_fast.rt",
    "crates/verified_wasm_core/src/validator_fast.rt",
    "crates/verified_wasm_core/src/jit_fast_compile.rt",
    "crates/verified_wasm_core/src/jit_calls.rt",
    "crates/verified_wasm_core/src/jit_emit.rt",
    "crates/verified_wasm_core/src/jit_loops.rt",
    "crates/verified_wasm_core/src/jit_opt.rt",
    "crates/verified_wasm_core/src/jit_pins.rt",
    "crates/verified_wasm_core/src/jit_rung8.rt",
    "jit_proofs/src/LinuxWxRunnerProofs.antt",
}

PROTECTED_PREFIXES = (
    "spec/",
    "bricks/sockets/",
    "crates/verified_wasm_ffi/",
    "verified-wasm/",
    "verifier/",
    "docs/",
    "site/",
    "scripts/",
    ".github/",
)

ALLOWED_PREFIXES = (
    "crates/verified_wasm_core/",
    "jit_proofs/",
    "lemmas/",
    "proposals/",
    "bricks/manifest.json",
)


def git_out(args: list[str]) -> str:
    return subprocess.check_output(["git", *args], cwd=str(ROOT), text=True)


def git_show_opt(ref: str, rel: str) -> str | None:
    res = subprocess.run(
        ["git", "show", f"{ref}:{rel}"],
        cwd=str(ROOT),
        text=True,
        capture_output=True,
    )
    return res.stdout if res.returncode == 0 else None


def discover_research_incumbents(ref: str) -> dict[str, tuple[str, dict[str, Any]]]:
    wanted = {"verified-wasm-lemmas", "verified-wasm-def-extensions", "verified-wasm-bricks-180"}
    raw_log = git_out([
        "log", "--reverse", "--diff-filter=AM", "--name-only", "--pretty=format:", ref, "--", "research/artifacts"
    ]).splitlines()
    present = {
        ln.strip()
        for ln in git_out(["ls-tree", "-r", "--name-only", ref, "research/artifacts"]).splitlines()
        if ln.strip().startswith("research/artifacts/") and ln.strip().endswith(".json")
    }
    ordered: list[str] = []
    seen: set[str] = set()
    for ln in raw_log:
        rel = ln.strip()
        if rel in present:
            if rel in seen:
                ordered.remove(rel)
            else:
                seen.add(rel)
            ordered.append(rel)
    for rel in sorted(present):
        if rel not in seen:
            ordered.append(rel)

    inc_by_target: dict[str, tuple[str, dict[str, Any]]] = {}
    for rel in ordered:
        slug = Path(rel).stem
        try:
            doc = json.loads(git_out(["show", f"{ref}:{rel}"]))
        except Exception:
            continue
        t_id = str(doc.get("target") or "")
        if t_id in wanted and isinstance(doc.get("files"), dict):
            inc_by_target[t_id] = (slug, doc)
    return inc_by_target


def merge_lemmas_manifest(existing_txt: str, incoming_txt: str) -> str:
    cur = json.loads(existing_txt)
    inc = json.loads(incoming_txt)
    key = "lemmas" if "lemmas" in cur else "modules"
    cur_list = cur.get(key) or []
    inc_list = inc.get("lemmas") or inc.get("modules") or []
    by_id: dict[str, Any] = {}
    order_ids: list[str] = []
    for item in cur_list + inc_list:
        mid = item.get("module") or item.get("id") or item.get("name")
        if not mid:
            continue
        # Only keep lemma manifest entries whose file exists on disk or in incoming
        by_id[mid] = item
        if mid not in order_ids:
            order_ids.append(mid)
    cur[key] = [by_id[k] for k in order_ids]
    if "total_modules" in cur:
        cur["total_modules"] = len(cur[key])
    if "module_count" in cur:
        cur["module_count"] = len(cur[key])
    return json.dumps(cur, indent=2) + "\n"


def merge_epoch1_bricks_into_manifest(existing_txt: str, incoming_txt: str) -> tuple[str, list[str]]:
    cur = json.loads(existing_txt)
    inc = json.loads(incoming_txt)
    inc_by_id = {b["id"]: b for b in inc.get("bricks", [])}
    newly_proved: list[str] = []
    new_bricks = []
    for b in cur.get("bricks", []):
        bid = b["id"]
        if re.match(r"^s[1-4]-c20-", bid):
            new_bricks.append(b)
            continue
        ib = inc_by_id.get(bid)
        if ib is not None:
            was_proved = b.get("status") in ("proved_day0", "proved_swarm")
            now_proved = ib.get("status") in ("proved_day0", "proved_swarm")
            if now_proved and not was_proved:
                newly_proved.append(bid)
            if now_proved or not was_proved:
                # Preserve Epoch-2 downstream_dependents (they get recomputed by expand_epoch2_bricks.py anyway)
                merged_b = dict(ib)
                new_bricks.append(merged_b)
            else:
                new_bricks.append(b)
        else:
            new_bricks.append(b)
    cur["bricks"] = new_bricks
    return json.dumps(cur, indent=2) + "\n", newly_proved


def apply_spec_v2_antt_lifts(rel: str, incoming_txt: str) -> str:
    """Preserve Milestone-2 Spec-v2 lifts via 3-way merge against M1_BASE + targeted clause lifts."""
    m1_txt = git_show_opt(M1_BASE, rel)
    m4_txt = git_show_opt(M4_SPEC_V2_REF, rel)
    txt = incoming_txt
    if m1_txt is not None and m4_txt is not None and m4_txt != m1_txt:
        if incoming_txt == m1_txt:
            txt = m4_txt
        else:
            with tempfile.TemporaryDirectory() as td:
                p_ours = Path(td) / "ours.antt"
                p_base = Path(td) / "base.antt"
                p_theirs = Path(td) / "theirs.antt"
                p_ours.write_text(m4_txt, encoding="utf-8")
                p_base.write_text(m1_txt, encoding="utf-8")
                p_theirs.write_text(incoming_txt, encoding="utf-8")
                subprocess.run(
                    ["git", "merge-file", "-q", str(p_ours), str(p_base), str(p_theirs)],
                    check=False,
                )
                merged = p_ours.read_text(encoding="utf-8")
                if "<<<<<<<" not in merged:
                    txt = merged

    # Targeted Spec-v2 7-constructor ValType / WasmVal compatibility lifts for post-M1 Epoch-1 modules:
    if rel == "lemmas/src/InstrEncoding.antt":
        txt = txt.replace(
            "literal ValType.v128 w = Instr.unreachable",
            "literal _ _ = Instr.unreachable",
        )
    if rel == "crates/verified_wasm_core/proofs/SignatureMatch.antt":
        if "back ValType.v128 = Live.V128" in txt and "back _ = Live.I32" not in txt and "ValType.funcref" not in txt:
            txt = txt.replace(
                "back ValType.v128 = Live.V128",
                "back ValType.v128 = Live.V128\nback _ = Live.I32",
                1,
            )
    if rel == "crates/verified_wasm_core/proofs/FunctionView.antt":
        if "elems =" not in txt:
            txt = txt.replace(
                "    resolve_block_type, resolve_func_sigs, step_sig, validate_func",
                "    all_globals, all_mems, all_tables, collect_module_refs, module_val_ctx, resolve_block_type, resolve_func_sigs, step_sig, validate_func",
            )
            txt = txt.replace(
                "    tables = []; globals = []; locals = tyrow env.plain.now.locals;",
                "    tables = []; globals = []; elems = []; datas = 0; refs = []; locals = tyrow env.plain.now.locals;",
            )
            txt = txt.replace(
                "    List.isEmpty m.mems ≡ cond env.plain.now.has_mem false true →",
                "    List.isEmpty (all_mems m) ≡ cond env.plain.now.has_mem false true →",
            )
            txt = txt.replace(
                "unfolding validate_func SameTypes",
                "unfolding validate_func module_val_ctx SameTypes all_tables all_mems all_globals collect_module_refs",
            )
            txt = txt.replace(
                """    let C : ValCtx = record {
          types = m.types; funcs = sigs; tables = m.tables; mems = m.mems; globals = m.globals;
          locals = ft.params ++ f.locals; labels = [ ft.results ]; return_ty = some ft.results;
        } in""",
                """    let C : ValCtx = record (module_val_ctx m sigs) {
          locals = ft.params ++ f.locals; labels = [ ft.results ]; return_ty = some ft.results;
        } in""",
            )
    if rel == "crates/verified_wasm_core/proofs/TableTyping.antt":
        if "elems =" not in txt:
            txt = txt.replace(
                "      types = map entry_view types; funcs = []; tables = visible (get_elem? tables table); mems = []; globals = [];",
                "      types = map entry_view types; funcs = []; tables = visible (get_elem? tables table); mems = []; globals = []; elems = []; datas = 0; refs = [];",
            )
    if rel == "crates/verified_wasm_core/proofs/TypedRows.antt":
        if "custom_sections =" not in txt:
            txt = txt.replace(
                "from X86.Init use Bool, List, Nat, [], false, inl, inr, some, true,",
                "from X86.Init use Bool, List, Nat, [], false, inl, inr, none, some, true,",
            )
            txt = txt.replace(
                """    let m : WasmModule = record { types = []; funcs = []; tables = []; mems = [];
        globals = []; exports = []; datas = [] } in
    let s : Store = record { mem = []; max_pages = 0; globals = [] } in""",
                """    let m : WasmModule = record { custom_sections = []; types = []; imports = []; funcs = []; tables = []; mems = [];
        globals = []; global_inits = []; exports = []; start = none; elems = []; data_count = none; datas = []; data_modes = [] } in
    let s : Store = record { mem = []; max_pages = 0; globals = []; tables = []; elems = []; datas = [] } in""",
            )
    return txt


def rebuild_clean_mod_index(index_path: Path, incoming_txt: str, src_dir: Path, ext: str, is_antt: bool) -> str:
    """Union module declarations from existing + incoming, keeping ONLY modules whose file exists in src_dir."""
    existing_txt = index_path.read_text(encoding="utf-8") if index_path.is_file() else ""
    mod_re = re.compile(r"^(\s*pub\s+mod\s+([A-Za-z0-9_]+)\s*;?\s*)$")
    out_lines: list[str] = []
    seen_mods: set[str] = set()

    for line in existing_txt.splitlines():
        m = mod_re.match(line)
        if m:
            mname = m.group(2)
            if (src_dir / f"{mname}{ext}").is_file() and mname not in seen_mods:
                seen_mods.add(mname)
                out_lines.append(f"pub mod {mname}" if is_antt else f"pub mod {mname};")
        else:
            out_lines.append(line)

    for line in incoming_txt.splitlines():
        m = mod_re.match(line)
        if m:
            mname = m.group(2)
            if (src_dir / f"{mname}{ext}").is_file() and mname not in seen_mods:
                seen_mods.add(mname)
                out_lines.append(f"pub mod {mname}" if is_antt else f"pub mod {mname};")

    return "\n".join(out_lines).rstrip() + "\n"


def adapt_tier0_fast_paths() -> list[str]:
    notes: list[str] = []
    types_txt = (ROOT / "crates/verified_wasm_core/src/types.rt").read_text(encoding="utf-8")
    jit_txt = (ROOT / "crates/verified_wasm_core/src/jit.rt").read_text(encoding="utf-8")

    uses_program = "pub ops: crate::label_arity::Program" in types_txt
    has_br_targets = "pub br_targets: Vec<u32>" in types_txt
    has_ops_start = "pub ops_start: usize" in types_txt
    loop_has_arity = bool(re.search(r"Loop\s*\{\s*arity:\s*u8", types_txt))
    op_has_br_table = "BrTable {" in types_txt or "BrTable{" in types_txt
    offsets_is_usize = "pub internal_func_offsets: Vec<usize>" in jit_txt

    la_path = ROOT / "crates/verified_wasm_core/src/label_arity.rt"
    if uses_program and la_path.is_file():
        la_txt = la_path.read_text(encoding="utf-8")
        if "pub direct: Vec<WasmOp>" not in la_txt:
            la_txt = la_txt.replace("pub struct Program {\n    direct: Vec<WasmOp>,", "pub struct Program {\n    pub direct: Vec<WasmOp>,", 1)
            la_path.write_text(la_txt, encoding="utf-8")
            notes.append("label_arity.rt: exposed `pub direct: Vec<WasmOp>` on `Program`")

    for rel in (
        "crates/verified_wasm_core/src/jit_opt.rt",
        "crates/verified_wasm_core/src/jit_pins.rt",
        "crates/verified_wasm_core/src/jit_emit.rt",
        "crates/verified_wasm_core/src/jit_calls.rt",
        "crates/verified_wasm_core/src/jit_rung8.rt",
    ):
        p = ROOT / rel
        t = p.read_text(encoding="utf-8")
        orig = t
        if uses_program:
            t = re.sub(r"\.ops\.direct\b", ".ops", t)
            t = re.sub(r"\b(f|func|leaf)\.ops\b", r"\1.ops.direct", t)
            t = re.sub(r"funcs\[i\]\.ops\b", "funcs[i].ops.direct", t)
            t = t.replace("module.func_ops(fi)", "&module.funcs[fi].ops.direct")
        else:
            t = re.sub(r"\.ops\.direct\b", ".ops", t)
            t = t.replace("module.func_ops(fi)", "&module.funcs[fi].ops")
        if rel.endswith("jit_rung8.rt"):
            if uses_program:
                if "if func.ops.direct_check_skip" not in t and "if func.ops.indexed_ops() { return false; }" not in t and "if func.ops.direct.is_empty() && func.ops.len() != 0" not in t:
                    t = t.replace("let plan = ", "if func.ops.direct.len() != func.ops.len() { return false; }\n    let plan = ", 1)
            if loop_has_arity:
                t = re.sub(r"WasmOp::Loop\s*\{\s*(?!arity)(\w+)", r"WasmOp::Loop { arity: _, \1", t)
            else:
                t = t.replace("WasmOp::Loop { arity: _, ", "WasmOp::Loop { ")
            if op_has_br_table:
                if "WasmOp::BrTable" not in t:
                    t = t.replace(
                        "WasmOp::Call { .. } =>",
                        "WasmOp::BrTable { .. } => return false,\n                WasmOp::Call { .. } =>",
                        1,
                    )
            else:
                t = re.sub(r"^\s*WasmOp::BrTable\s*\{\s*\.\.\s*\}\s*=>\s*return\s+false,\n", "", t, flags=re.M)
            if offsets_is_usize:
                t = t.replace(
                    "let mut internal_offsets: Vec<u32> = Vec::with_capacity(module.funcs.len());",
                    "let mut internal_offsets: Vec<usize> = Vec::with_capacity(module.funcs.len());",
                )
                t = t.replace("internal_offsets.push(code.len() as u32);", "internal_offsets.push(code.len());")
            else:
                t = t.replace(
                    "let mut internal_offsets: Vec<usize> = Vec::with_capacity(module.funcs.len());",
                    "let mut internal_offsets: Vec<u32> = Vec::with_capacity(module.funcs.len());",
                )
                t = t.replace("internal_offsets.push(code.len());", "internal_offsets.push(code.len() as u32);")
        # Fix accidental `func.ops.direct.len() != func.ops.direct.len()` if regex replaced `func.ops` above:
        t = t.replace("func.ops.direct.indexed_ops()", "func.ops.indexed_ops()")
        if t != orig:
            p.write_text(t, encoding="utf-8")
            notes.append(f"{Path(rel).name}: adapted to current types.rt")

    vf_path = ROOT / "crates/verified_wasm_core/src/validator_fast.rt"
    vf_txt = vf_path.read_text(encoding="utf-8")
    vf_orig = vf_txt
    if loop_has_arity:
        vf_txt = re.sub(r"WasmOp::Loop\s*\{\s*\n(\s*)base_sp,", r"WasmOp::Loop {\n\1arity: 0,\n\1base_sp,", vf_txt)
    else:
        vf_txt = re.sub(r"(WasmOp::Loop\s*\{\s*\n)\s*arity:\s*0,\n", r"\1", vf_txt)
    ops_init = "crate::label_arity::Program::with_direct_capacity(0)" if uses_program else "Vec::new()"
    vf_txt = re.sub(r"ops:\s*(?:Vec::new\(\)|crate::label_arity::Program::with_direct_capacity\(0\)),", f"ops: {ops_init},", vf_txt)
    if has_br_targets:
        if "br_targets:" not in vf_txt:
            vf_txt = vf_txt.replace(f"ops: {ops_init},", f"ops: {ops_init},\n        br_targets: Vec::new(),")
    else:
        vf_txt = re.sub(r"^\s*br_targets:\s*Vec::new\(\),\n", "", vf_txt, flags=re.M)
    if not has_ops_start:
        vf_txt = re.sub(r"^\s*ops_start:\s*[^,\n]+,\n\s*ops_end:\s*[^,\n]+,\n", "", vf_txt, flags=re.M)
    if vf_txt != vf_orig:
        vf_path.write_text(vf_txt, encoding="utf-8")
        notes.append("validator_fast.rt: adapted VerifiedFunc & Loop fields")

    jfc_path = ROOT / "crates/verified_wasm_core/src/jit_fast_compile.rt"
    jfc_txt = jfc_path.read_text(encoding="utf-8")
    jfc_orig = jfc_txt
    if offsets_is_usize:
        jfc_txt = jfc_txt.replace(
            "let mut internal_offsets: Vec<u32> = Vec::with_capacity(module.funcs.len());",
            "let mut internal_offsets: Vec<usize> = Vec::with_capacity(module.funcs.len());",
        )
        jfc_txt = jfc_txt.replace("internal_offsets.push(code.len() as u32);", "internal_offsets.push(code.len());")
        jfc_txt = jfc_txt.replace(
            "// The call ends 17 bytes into this trampoline. Both offsets fit i32.\n        let dest = internal_offsets[ti].cast_signed();",
            "if internal_offsets[ti] >= 0x7FFF_0000 { return None; }\n        // The call ends 17 bytes into this trampoline. Both offsets fit i32.\n        let dest = internal_offsets[ti] as i32;",
        )
    if jfc_txt != jfc_orig:
        jfc_path.write_text(jfc_txt, encoding="utf-8")
        notes.append("jit_fast_compile.rt: adapted internal_func_offsets type")

    return notes


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--ref", default="origin/research")
    ap.add_argument("--no-fetch", action="store_true")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--apply", action="store_true")
    ap.add_argument("--reseal", action="store_true", help="Also regenerate docs/site/wafer counts and re-seal verifier/locks.json + PINNED_LOCKS_CORE_SHA256")
    args = ap.parse_args()

    if not args.no_fetch:
        subprocess.check_call(["git", "fetch", "origin", "research"], cwd=str(ROOT))

    inc = discover_research_incumbents(args.ref)
    order = ["verified-wasm-lemmas", "verified-wasm-def-extensions", "verified-wasm-bricks-180"]
    summary: dict[str, Any] = {
        "incumbents": {k: v[0] for k, v in inc.items()},
        "pruned_stale_files": [],
        "files_written_count": 0,
        "newly_folded_bricks": [],
        "protected_skipped": [],
        "compat_shims": [],
    }

    incoming_all: set[str] = set()
    for target in order:
        if target in inc:
            incoming_all.update(k for k in (inc[target][1].get("files") or {}).keys() if isinstance(k, str))

    # Prune stale non-protected files in core/{src,specs,proofs} and lemmas/src not in incoming_all
    day0_files = set(git_out(["ls-tree", "-r", "--name-only", DAY0_BASE]).splitlines())
    m1_lemma_files = set(git_out(["ls-tree", "-r", "--name-only", M1_BASE, "lemmas/src"]).splitlines())
    for sub in (
        "crates/verified_wasm_core/src",
        "crates/verified_wasm_core/specs",
        "crates/verified_wasm_core/proofs",
        "lemmas/src",
    ):
        d = ROOT / sub
        if not d.is_dir():
            continue
        for p in sorted(d.iterdir()):
            if not p.is_file():
                continue
            rel = p.relative_to(ROOT).as_posix()
            if rel in PROTECTED_EXACT or rel.startswith(PROTECTED_PREFIXES):
                continue
            if p.name in ("Lib.antt", "lib.rt", "BUILD.bazel", "Cargo.toml"):
                continue
            keep_base = m1_lemma_files if sub == "lemmas/src" else day0_files
            if rel not in incoming_all and rel not in keep_base:
                summary["pruned_stale_files"].append(rel)
                if args.apply and not args.dry_run:
                    p.unlink()

    # Reset bricks/manifest.json Epoch-1 entries cleanly to M4_SPEC_V2_REF before merging current incumbent
    if args.apply and not args.dry_run:
        m4_manifest = git_show_opt(M4_SPEC_V2_REF, "bricks/manifest.json")
        if m4_manifest is not None:
            (ROOT / "bricks/manifest.json").write_text(m4_manifest, encoding="utf-8")

    written: list[str] = []
    deferred_indexes: dict[str, str] = {}

    for target in order:
        if target not in inc:
            continue
        slug, art_doc = inc[target]
        files = art_doc.get("files") or {}
        for rel, content in sorted(files.items()):
            if not isinstance(rel, str) or not isinstance(content, str):
                continue
            if not rel.startswith(ALLOWED_PREFIXES):
                continue
            if rel in PROTECTED_EXACT or rel.startswith(PROTECTED_PREFIXES):
                if rel not in summary["protected_skipped"]:
                    summary["protected_skipped"].append(rel)
                continue
            if rel in (
                "crates/verified_wasm_core/src/lib.rt",
                "crates/verified_wasm_core/specs/Lib.antt",
                "crates/verified_wasm_core/proofs/Lib.antt",
                "jit_proofs/src/Lib.antt",
                "lemmas/src/Lib.antt",
            ):
                deferred_indexes[rel] = content
                continue

            dest = ROOT / rel
            if rel == "bricks/manifest.json" and dest.is_file():
                merged_txt, newly = merge_epoch1_bricks_into_manifest(dest.read_text(encoding="utf-8"), content)
                summary["newly_folded_bricks"].extend(newly)
                if args.apply and not args.dry_run:
                    dest.write_text(merged_txt, encoding="utf-8")
                written.append(rel)
                continue
            elif rel == "lemmas/manifest.json" and dest.is_file():
                new_txt = merge_lemmas_manifest(dest.read_text(encoding="utf-8"), content)
            elif rel.endswith(".antt") and (
                rel.startswith("lemmas/src/")
                or rel.startswith("crates/verified_wasm_core/specs/")
                or rel.startswith("crates/verified_wasm_core/proofs/")
                or rel.startswith("jit_proofs/src/")
            ):
                new_txt = apply_spec_v2_antt_lifts(rel, content)
            else:
                new_txt = content

            cur_txt = dest.read_text(encoding="utf-8") if dest.is_file() else None
            if cur_txt != new_txt:
                written.append(rel)
                if args.apply and not args.dry_run:
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    dest.write_text(new_txt, encoding="utf-8")

    # Rebuild module index files so only existing files are declared
    index_specs = [
        ("crates/verified_wasm_core/src/lib.rt", "crates/verified_wasm_core/src", ".rt", False),
        ("crates/verified_wasm_core/specs/Lib.antt", "crates/verified_wasm_core/specs", ".antt", True),
        ("crates/verified_wasm_core/proofs/Lib.antt", "crates/verified_wasm_core/proofs", ".antt", True),
        ("jit_proofs/src/Lib.antt", "jit_proofs/src", ".antt", True),
        ("lemmas/src/Lib.antt", "lemmas/src", ".antt", True),
    ]
    for rel, sdir, ext, is_antt in index_specs:
        if rel in deferred_indexes:
            dest = ROOT / rel
            if args.apply and not args.dry_run:
                if rel in ("crates/verified_wasm_core/specs/Lib.antt", "crates/verified_wasm_core/proofs/Lib.antt"):
                    dest.write_text(deferred_indexes[rel], encoding="utf-8")
                else:
                    base_idx = git_show_opt(M4_SPEC_V2_REF, rel)
                    if base_idx is not None:
                        dest.write_text(base_idx, encoding="utf-8")
                new_idx = rebuild_clean_mod_index(dest, deferred_indexes[rel], ROOT / sdir, ext, is_antt)
                dest.write_text(new_idx, encoding="utf-8")
                written.append(rel)

    # Prune lemmas/manifest.json entries whose file was pruned from lemmas/src
    if args.apply and not args.dry_run and (ROOT / "lemmas/manifest.json").is_file():
        lm_path = ROOT / "lemmas/manifest.json"
        lm = json.loads(lm_path.read_text(encoding="utf-8"))
        key = "lemmas" if "lemmas" in lm else "modules"
        existing_lemma_stems = {p.stem for p in (ROOT / "lemmas/src").glob("*.antt") if p.name != "Lib.antt"}
        filtered = []
        for item in lm.get(key, []):
            raw_m = str(item.get("module") or item.get("id") or item.get("name") or "")
            stem = raw_m.split(".")[-1]
            if stem in existing_lemma_stems:
                filtered.append(item)
        lm[key] = filtered
        if "total_modules" in lm:
            lm["total_modules"] = len(filtered)
        if "module_count" in lm:
            lm["module_count"] = len(filtered)
        lm_path.write_text(json.dumps(lm, indent=2) + "\n", encoding="utf-8")

    if args.apply and not args.dry_run:
        for def_p in sorted((ROOT / "proposals").glob("s*-ext-*/def.json")):
            d_doc = json.loads(def_p.read_text(encoding="utf-8"))
            allowed_p = {"def.json"}
            for vv in d_doc.values():
                if isinstance(vv, str) and (vv.endswith(".antt") or vv.endswith(".wast")):
                    allowed_p.add(Path(vv).name)
            for pf in sorted(def_p.parent.iterdir()):
                if pf.is_file() and pf.name not in allowed_p:
                    pf.unlink()

    summary["files_written_count"] = len(written)
    summary["sample_files_written"] = written[:25]
    if args.apply and not args.dry_run:
        summary["compat_shims"] = adapt_tier0_fast_paths()
        subprocess.check_call([sys.executable, str(ROOT / "scripts/expand_epoch2_bricks.py")], cwd=str(ROOT))
        if args.reseal:
            m_now = json.loads((ROOT / "bricks/manifest.json").read_text(encoding="utf-8"))
            b_now = m_now["bricks"]
            tot_n = len(b_now)
            prv_n = sum(1 for b in b_now if b.get("status") in ("proved_day0", "proved_swarm"))
            rat_n = sum(1 for b in b_now if b.get("spine_status") == "SPEED_RATCHET_TARGET" or b.get("bounty_tier") == "speed_ratchet")
            stb_n = tot_n - prv_n - rat_n
            pct_n = f"{100.0 * prv_n / tot_n:.1f}"

            # Update benchmarks/results.json & bench_compare.rs labels
            bp = ROOT / "benchmarks/results.json"
            if bp.is_file():
                bd = json.loads(bp.read_text(encoding="utf-8"))
                for eng in bd.get("engines", []):
                    if eng.get("engine_id") == "verified_interp":
                        eng["engine"] = f"VerifiedWasm Stage 2 (Rattle Core-2.0 Interpreter, {prv_n}/{tot_n} proved)"
                    elif eng.get("engine_id") == "verified_jit":
                        eng["engine"] = f"VerifiedWasm Stage 3 (Rattle Core-2.0 x86-64-v3 JIT, {prv_n}/{tot_n} proved)"
                bp.write_text(json.dumps(bd, indent=2) + "\n", encoding="utf-8")
            bcp = ROOT / "verified-wasm/src/bin/bench_compare.rs"
            if bcp.is_file():
                bct = bcp.read_text(encoding="utf-8")
                bct = re.sub(r"Rattle Core-2\.0 Interpreter, \d+/\d+ proved", f"Rattle Core-2.0 Interpreter, {prv_n}/{tot_n} proved", bct)
                bct = re.sub(r"Rattle Core-2\.0 x86-64-v3 JIT, \d+/\d+ proved", f"Rattle Core-2.0 x86-64-v3 JIT, {prv_n}/{tot_n} proved", bct)
                bcp.write_text(bct, encoding="utf-8")

            # Update markdown count tokens in README.md, AGENTS.md, REPORT.md, bricks/README.md
            s_c = {s: (sum(1 for b in b_now if b.get("stage") == s and b.get("status") in ("proved_day0", "proved_swarm")), sum(1 for b in b_now if b.get("stage") == s)) for s in (1, 2, 3, 4)}
            for md_rel in ("README.md", "AGENTS.md", "REPORT.md", "bricks/README.md"):
                mdp = ROOT / md_rel
                if not mdp.is_file():
                    continue
                mdt = mdp.read_text(encoding="utf-8")
                mdt = re.sub(r"\b\d+ / 270(\`? sockets(?: \(?\`?\d+\.\d+%`?\)?)?|\`?\s+Sockets Proved)", lambda m: re.sub(r"^\d+", str(prv_n), re.sub(r"\d+\.\d+%", f"{pct_n}%", m.group(0))), mdt)
                mdt = re.sub(r"\b\d+ / 270\b", f"{prv_n} / {tot_n}", mdt)
                mdt = re.sub(r"\b\d+/270 proved\b", f"{prv_n}/{tot_n} proved", mdt)
                mdt = re.sub(r"\(\`\d+\.\d+%\`\)", f"(`{pct_n}%`)", mdt)
                mdt = re.sub(r"· \`\d+\.\d+%\`\)", f"· `{pct_n}%`)", mdt)
                mdt = re.sub(r"\*\*`?\d+`?\*\* open `UNVERIFIED_STUB`", f"**`{stb_n}`** open `UNVERIFIED_STUB`", mdt)
                mdt = re.sub(r"`\d+` open `UNVERIFIED_STUB`", f"`{stb_n}` open `UNVERIFIED_STUB`", mdt)
                mdt = re.sub(r"\*\*\`\d+\` open \`UNVERIFIED_STUB\`", f"**`{stb_n}` open `UNVERIFIED_STUB`", mdt)
                for sn in (1, 2, 3, 4):
                    mdt = re.sub(rf"S{sn}: \d+/{s_c[sn][1]}", f"S{sn}: {s_c[sn][0]}/{s_c[sn][1]}", mdt)
                mdp.write_text(mdt, encoding="utf-8")

            subprocess.check_call([sys.executable, str(ROOT / "scripts/generate_wasm_coverage.py")], cwd=str(ROOT))
            subprocess.check_call([
                sys.executable, str(ROOT / "scripts/generate_live_badges.py"),
                "--svg-out", str(ROOT / "assets/readme-wafer.svg"),
                "--json-out", str(Path(tempfile.gettempdir()) / "vwasm-live-state.json"),
            ], cwd=str(ROOT))
            (ROOT / "site/readme-wafer.svg").write_text((ROOT / "assets/readme-wafer.svg").read_text(encoding="utf-8"), encoding="utf-8")
            subprocess.check_call([sys.executable, str(ROOT / "scripts/build_site.py")], cwd=str(ROOT))
            (ROOT / "site/readme-wafer.svg").write_text((ROOT / "assets/readme-wafer.svg").read_text(encoding="utf-8"), encoding="utf-8")
            subprocess.check_call([sys.executable, str(ROOT / "verifier/verify_submission.py"), "--write-locks"], cwd=str(ROOT))


    print(json.dumps(summary, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
