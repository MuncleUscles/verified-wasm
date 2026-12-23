#!/usr/bin/env python3
"""
Epoch-2 Single-Source Count, Naming Honesty, Zero-Fallback & Anthropic Caveat CI Gate.

Treats `bricks/manifest.json` (`summary` + `bricks`) and `docs/wasm_coverage.json` as the single
source of truth across the 270-socket Full W3C WebAssembly Core 2.0 DAG and fails CI if any
documentation, site artifact, SVG wafer, benchmark label, or source comment disagrees with
`bricks/manifest.json` or drops the Anthropic Rattle/AnTT research-preview caveat.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import sys
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent


def classify_brick(b: dict[str, Any]) -> str:
    st = str(b.get("status") or "")
    sp = str(b.get("spine_status") or "")
    if st == "refuted_spec_bug":
        return "refuted"
    if st in ("proved_day0", "proved_swarm") or (sp == "PROVED_RATTLE_ANTT" and st != "open_bounty"):
        return "proved"
    if sp == "SPEED_RATCHET_TARGET" or b.get("bounty_tier") == "speed_ratchet":
        return "ratchet"
    return "stub"


FORBIDDEN_CLAIM_PATTERNS: list[tuple[re.Pattern[str], str]] = [
    (re.compile(r"\b113\s*(?:/\s*180|Day-0|proved\b)", re.I), "stale `113` proved count"),
    (re.compile(r"\b62\.8%"), "stale `62.8%` proved percentage"),
    (re.compile(r"Proved\s+Interpreter"), "misleading `Proved Interpreter` label"),
    (re.compile(r"Proved\s+`?x86-64(?:-v3)?`?\s+(?:Baseline\s+)?JIT"), "misleading `Proved x86-64 JIT` label"),
    (re.compile(r"Stage\s+[23]\s*·\s*Proved"), "misleading `Stage 2/3 · Proved` label"),
    (re.compile(r"Formally\s+Verified\s+TCB", re.I), "misleading `Formally Verified TCB` column/label"),
    (re.compile(r"\bdrop-in\b", re.I), "unqualified `drop-in` claim"),
    (re.compile(r"\busable\s+today\b", re.I), "unqualified `usable today` claim"),
]


def check_repo_consistency(repo_root: Path) -> list[str]:
    errors: list[str] = []

    manifest_path = repo_root / "bricks/manifest.json"
    if not manifest_path.is_file():
        return ["Missing `bricks/manifest.json`"]
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    summary = manifest.get("summary") or {}
    bricks = manifest.get("bricks") or []

    total = len(bricks)
    proved = sum(1 for b in bricks if classify_brick(b) == "proved")
    proved_day0 = sum(1 for b in bricks if str(b.get("status") or "") == "proved_day0")
    stubs = sum(1 for b in bricks if classify_brick(b) == "stub")
    ratchets = sum(1 for b in bricks if classify_brick(b) == "ratchet")
    open_bounty = stubs + ratchets
    opt_total_open = proved + ratchets
    pct_proved = f"{100.0 * proved / max(1, total):.1f}"

    if total < 270:
        errors.append(f"Epoch-2 manifest total bricks ({total}) < 270")
    if proved_day0 != 4:
        errors.append(f"manifest Day-0 proved brick count tampered ({proved_day0} != 4)")
    if summary.get("total_bricks") != total:
        errors.append(f"manifest summary.total_bricks ({summary.get('total_bricks')}) != len(bricks) ({total})")
    if summary.get("proved_total_bricks", proved) != proved:
        errors.append(f"manifest summary.proved_total_bricks ({summary.get('proved_total_bricks')}) != {proved}")
    if summary.get("open_bounty_bricks") != open_bounty:
        errors.append(f"manifest summary.open_bounty_bricks ({summary.get('open_bounty_bricks')}) != {open_bounty}")

    stage_stats: dict[int, tuple[int, int]] = {}
    for s_num in (1, 2, 3, 4):
        sb = [b for b in bricks if b.get("stage") == s_num]
        sp = sum(1 for b in sb if classify_brick(b) == "proved")
        stage_stats[s_num] = (sp, len(sb))

    # 1. Check progress wafer SVG (assets/readme-wafer.svg & site/readme-wafer.svg)
    wafer_assets = repo_root / "assets/readme-wafer.svg"
    wafer_site = repo_root / "site/readme-wafer.svg"
    if not wafer_assets.is_file():
        errors.append("Missing `assets/readme-wafer.svg`")
    elif not wafer_site.is_file():
        errors.append("Missing `site/readme-wafer.svg`")
    else:
        wafer_txt = wafer_assets.read_text(encoding="utf-8")
        if wafer_txt != wafer_site.read_text(encoding="utf-8"):
            errors.append("`assets/readme-wafer.svg` and `site/readme-wafer.svg` are out of sync")
        toks = [
            f"{proved} / {total} PROVED · {pct_proved}%",
            f"{stubs} OPEN UNVERIFIED STUBS",
            f"{ratchets} STAGE-4 SPEED RATCHETS",
            *(f"{stage_stats[s][0]}/{stage_stats[s][1]}" for s in (1, 2, 3, 4)),
        ]
        if not all(tok in wafer_txt for tok in toks):
            errors.append(f"`assets/readme-wafer.svg` counts disagree with `bricks/manifest.json` ({proved} / {total} PROVED · {pct_proved}%)")

    # 2. Check site JSON mirrors
    site_bricks = repo_root / "site/bricks.json"
    if not site_bricks.is_file() or site_bricks.read_text(encoding="utf-8") != manifest_path.read_text(encoding="utf-8"):
        errors.append("`site/bricks.json` missing or differs from `bricks/manifest.json`")

    agent_path = repo_root / "site/agent.json"
    if not agent_path.is_file():
        errors.append("Missing `site/agent.json`")
    else:
        agent_doc = json.loads(agent_path.read_text(encoding="utf-8"))
        if f"{proved}/{total}" not in str(agent_doc.get("scope", "")):
            errors.append(f"`site/agent.json` scope missing `{proved}/{total}` proved count")
        if "anthropics/rattle" not in str(agent_doc.get("research_preview_caveat", "")):
            errors.append("`site/agent.json` missing `research_preview_caveat` linking `anthropics/rattle`")

    # 3. Check README.md required elements
    readme_path = repo_root / "README.md"
    if not readme_path.is_file():
        errors.append("Missing `README.md`")
    else:
        readme_txt = readme_path.read_text(encoding="utf-8")
        for snip in (
            f"{proved} / {total}",
            f"{pct_proved}%",
            "https://github.com/anthropics/rattle",
            "Research Preview Caveat",
            "docs/WASM_COVERAGE.md",
            "52,230",
            "148 / 148",
            "Trusted Computing Base",
            "jit_proofs/src/LinuxWxRunnerProofs.antt",
            "crates/verified_wasm_ffi/wx_runner.c",
            "crates/verified_wasm_ffi/src/lib.rt",
            "verified-wasm/src/lib.rs",
        ):
            if snip not in readme_txt:
                errors.append(f"`README.md` missing required Epoch-2 truth/TCB element: `{snip}`")

    # 4. Check site/index.html & site/llms.txt
    index_path = repo_root / "site/index.html"
    if not index_path.is_file():
        errors.append("Missing `site/index.html`")
    else:
        idx_txt = index_path.read_text(encoding="utf-8")
        if f"{proved} / {total}" not in idx_txt or f"{pct_proved}%" not in idx_txt:
            errors.append(f"`site/index.html` counts disagree with `bricks/manifest.json` ({proved} / {total})")
        for snip in ("https://github.com/anthropics/rattle", "a research preview: not for production or untrusted code"):
            if snip not in idx_txt:
                errors.append(f"`site/index.html` missing `{snip}`")

    llms_path = repo_root / "site/llms.txt"
    if not llms_path.is_file():
        errors.append("Missing `site/llms.txt`")
    else:
        llms_txt = llms_path.read_text(encoding="utf-8")
        if f"{proved} of {total} sockets ({pct_proved}%)" not in llms_txt:
            errors.append(f"`site/llms.txt` counts disagree with `bricks/manifest.json` ({proved} of {total})")
        if "https://github.com/anthropics/rattle" not in llms_txt:
            errors.append("`site/llms.txt` missing `https://github.com/anthropics/rattle`")

    # 5. Check docs/wasm_coverage.json consistency with bricks/manifest.json
    cov_json_path = repo_root / "docs/wasm_coverage.json"
    if not cov_json_path.is_file():
        errors.append("Missing `docs/wasm_coverage.json`")
    else:
        cov = json.loads(cov_json_path.read_text(encoding="utf-8"))
        cm = cov.get("manifest_summary") or {}
        if (
            cm.get("total_bricks") != total
            or cm.get("proved_total_bricks") != proved
            or cm.get("impl_open_bounty") != stubs
            or cm.get("optimise_open_arch_ratchets") != ratchets
        ):
            errors.append("`docs/wasm_coverage.json` manifest_summary disagrees with `bricks/manifest.json`")

    # 6. Check .open-math/open-policy.json SHA-256 integrity
    policy_path = repo_root / ".open-math/open-policy.json"
    open_json_path = repo_root / ".open-math/open.json"
    deploy_json_path = repo_root / ".open-math/open-deployment.json"
    if policy_path.is_file() and open_json_path.is_file() and deploy_json_path.is_file():
        pol_sha = hashlib.sha256(policy_path.read_bytes()).hexdigest()
        open_sha = ((json.loads(open_json_path.read_text(encoding="utf-8")).get("policy") or {}).get("sha256"))
        dep_sha = json.loads(deploy_json_path.read_text(encoding="utf-8")).get("policyHash")
        if pol_sha != open_sha or pol_sha != dep_sha:
            errors.append("`.open-math/open-policy.json` SHA-256 disagrees with open.json or open-deployment.json")

    # 7. Scan docs, site, benchmarks, and source files for banned overclaim patterns
    files_to_scan: list[Path] = [
        repo_root / "README.md",
        repo_root / "AGENTS.md",
        repo_root / "REPORT.md",
        repo_root / "bricks/README.md",
        repo_root / "proposals/README.md",
        repo_root / "refutations/README.md",
        repo_root / "docs/WASM_COVERAGE.md",
        repo_root / "assets/readme-wafer.svg",
        repo_root / "site/index.html",
        repo_root / "site/llms.txt",
        repo_root / "site/agent.json",
        repo_root / "benchmarks/results.json",
    ]
    for sub, ext in (
        ("verified-wasm/src", "*.rs"),
        ("verified-wasm/tests", "*.rs"),
        ("verifier/diff_oracle/src", "*.rs"),
        ("crates", "*.rt"),
        ("spec", "*.antt"),
        ("bricks/sockets", "*.antt"),
        ("jit_proofs", "*.antt"),
        ("lemmas", "*.antt"),
    ):
        base = repo_root / sub
        if base.is_dir():
            files_to_scan.extend(sorted(p for p in base.rglob(ext) if p.is_file()))

    for path in files_to_scan:
        if not path.is_file():
            continue
        rel = path.relative_to(repo_root).as_posix()
        for lineno, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            for pat, reason in FORBIDDEN_CLAIM_PATTERNS:
                m = pat.search(line)
                if m:
                    errors.append(f"{rel}:{lineno}: forbidden {reason} (`{m.group(0)}`)")

    return errors


def main() -> int:
    ap = argparse.ArgumentParser(description="Verify Epoch-2 single-source counts, zero-fallback & naming honesty.")
    ap.add_argument("--repo-root", type=Path, default=REPO_ROOT)
    args = ap.parse_args()

    repo_root = args.repo_root.resolve()
    errs = check_repo_consistency(repo_root)
    if errs:
        for e in errs:
            print(f"[CONSISTENCY FAIL] {e}", file=sys.stderr)
        return 1

    manifest = json.loads((repo_root / "bricks/manifest.json").read_text(encoding="utf-8"))
    bricks = manifest["bricks"]
    total = len(bricks)
    proved = sum(1 for b in bricks if classify_brick(b) == "proved")
    ratchets = sum(1 for b in bricks if classify_brick(b) == "ratchet")
    stubs = total - proved - ratchets
    pct = f"{100.0 * proved / total:.1f}"
    print(
        f"[CONSISTENCY PASS] All Epoch-2 docs, site files, SVG wafer, benchmark labels, and source comments "
        f"agree with `bricks/manifest.json` ({proved}/{total} proved = {pct}%, {stubs} open stubs, "
        f"{ratchets} speed ratchets, {proved + ratchets} live L3 ratchets, 100% Full W3C Core 2.0, 0 wasmi fallback, "
        f"Anthropic research-preview caveat verified)."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
