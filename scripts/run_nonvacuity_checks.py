#!/usr/bin/env python3
"""
Dual-Kernel AnTT Non-Vacuity & Whole-Function Satisfiability Gate for VerifiedWasm.

Verifies on BOTH independent AnTT kernels (`antt` + `antt-core --kernel both`):
  (a) `verifier/nonvacuity/TrivialJitInhabitant.antt` (the pre-Fix-1 trivial `Stage3BaselineJitSocket`
      inhabitant that passed on `f8d3722`) FAILS to check against the `x86-model`-anchored contracts.
  (b) `verifier/nonvacuity/MutantRefutations.antt` proves `-> Prim.⊥` with zero axioms for three
      deliberately buggy x86-64 lowerings:
        1. `i32.add` emitted as `sub eax, ecx` (`[0x29, 0xC8]`)
        2. `i32.load` emitted without SFI bounds guard (`[0x48, 0x8B, 0x13, 0x8B, 0x04, 0x02]`)
        3. `jmp rel32` emitted with wrong target displacement (`[0xE9, 0x04, 0x00, 0x00, 0x00]`)
  (c) `verifier/nonvacuity/AddFuncWitness.antt` inhabits `Stage3CompiledFuncSocket add_i32_module 0`
      (`Theorem1_SandboxContainment` + `Theorem2_SemanticEquivalence` over `ExecutesOnModel`) for
      `(func (param i32 i32) (result i32) local.get 0; local.get 1; i32.add)` with zero axioms.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time


VERIFY_PINS_ANTT = """\
from NonVacuityCheck.AddFuncWitness use add_i32_module, proved_add_func_witness
from NonVacuityCheck.MutantRefutations use
    mutant1_bytes, mutant1_i32_add_as_sub_refuted,
    mutant2_bytes, mutant2_load32_without_sfi_guard_refuted,
    mutant3_bytes, mutant3_branch_wrong_target_disp_refuted
from VerifiedWasmJitProofs.LinuxWxRunnerProofs use proved_linux_wx_runner_witness
from VerifiedWasmSockets.Sockets use
    Stage3BranchLoweringSocket, Stage3CompiledFuncSocket, Stage3LinuxWxRunnerSocket,
    Stage3MemLoad32Socket, Stage3RegAlu32Socket
from VerifiedWasmSpec.Syntax use I32BinOp
from X86.Init use ◌≡◌

pub pin_mutant1 :
    (s : Stage3RegAlu32Socket I32BinOp.add) → s.emitted_bytes ≡ mutant1_bytes → Prim.⊥
pin_mutant1 = mutant1_i32_add_as_sub_refuted

pub pin_mutant2 :
    (s : Stage3MemLoad32Socket (record { align = 2; offset = 0 }))
    → s.emitted_bytes ≡ mutant2_bytes → Prim.⊥
pin_mutant2 = mutant2_load32_without_sfi_guard_refuted

pub pin_mutant3 :
    (s : Stage3BranchLoweringSocket 0 12) → s.emitted_bytes ≡ mutant3_bytes → Prim.⊥
pin_mutant3 = mutant3_branch_wrong_target_disp_refuted

pub pin_add_func_witness : Stage3CompiledFuncSocket add_i32_module 0
pin_add_func_witness = proved_add_func_witness

pub pin_linux_wx_runner : Stage3LinuxWxRunnerSocket
pin_linux_wx_runner = proved_linux_wx_runner_witness
"""

FORBIDDEN_ANTT_PATTERNS: list[tuple[re.Pattern[str], str]] = [
    (re.compile(r"(?m)^\s*(?:pub\s+)?axiom\b"), "axiom declaration"),
    (re.compile(r"(?m)^\s*(?:pub\s+)?postulate\b"), "postulate declaration"),
    (re.compile(r"\{!"), "proof hole `{!...}`"),
    (re.compile(r"\b(?:sorry|admit)\b"), "unfinished proof token"),
]


def resolve_rattle_sdk(repo_root: Path, env: dict[str, str]) -> Path:
    candidates: list[Path] = []
    if env.get("RATTLE_HOME"):
        candidates.append(Path(env["RATTLE_HOME"]))
    for rel_link in (".rattle-sdk", "third_party/rattle_sdk"):
        link = repo_root / rel_link
        if link.exists():
            candidates.append(link.resolve())
    candidates.extend([
        Path("/opt/rattle/rattle"),
        Path("/opt/rattle"),
        Path.home() / "Dev/rattle/rattle",
        Path("/home/edgars/Dev/rattle/rattle"),
    ])
    for c in candidates:
        if (c / "antt").exists() and (c / "compiler").exists():
            return c.resolve()
    raise RuntimeError(
        "Could not locate Rattle + AnTT SDK (checked RATTLE_HOME, .rattle-sdk, "
        "/opt/rattle/rattle, ~/Dev/rattle/rattle)."
    )


def find_antt_bins(rattle_sdk: Path, env: dict[str, str]) -> tuple[Path, Path]:
    candidates = [
        rattle_sdk.parent / "antt/target/release",
        rattle_sdk / "build/cargo/release",
        Path("/opt/rattle/bin"),
    ]
    antt_bin: Path | None = None
    antt_core_bin: Path | None = None
    for d in candidates:
        if antt_bin is None and (d / "antt").is_file():
            antt_bin = d / "antt"
        if antt_core_bin is None and (d / "antt-core").is_file():
            antt_core_bin = d / "antt-core"
    if antt_bin is None:
        w = shutil.which("antt", path=env.get("PATH"))
        if w:
            antt_bin = Path(w)
    if antt_core_bin is None:
        w = shutil.which("antt-core", path=env.get("PATH"))
        if w:
            antt_core_bin = Path(w)
    if antt_bin is None or antt_core_bin is None:
        raise RuntimeError("Could not locate `antt` and `antt-core` binaries.")
    return antt_bin, antt_core_bin


def strip_line_comments(src: str) -> str:
    return "\n".join(line.split("--", 1)[0] for line in src.splitlines())


def run_nonvacuity_suite(repo_root: Path, jobs: int = 4) -> tuple[list[str], dict[str, object]]:
    t0 = time.monotonic()
    env = os.environ.copy()
    errors: list[str] = []

    triv_path = repo_root / "verifier/nonvacuity/TrivialJitInhabitant.antt"
    mut_path = repo_root / "verifier/nonvacuity/MutantRefutations.antt"
    wit_path = repo_root / "verifier/nonvacuity/AddFuncWitness.antt"
    for p in (triv_path, mut_path, wit_path):
        if not p.is_file() or p.is_symlink():
            return [f"Missing required non-vacuity AnTT file: `{p.relative_to(repo_root)}`"], {}

    for p in (mut_path, wit_path):
        code_only = strip_line_comments(p.read_text(encoding="utf-8"))
        for pat, desc in FORBIDDEN_ANTT_PATTERNS:
            if pat.search(code_only):
                errors.append(f"`{p.relative_to(repo_root)}` contains forbidden {desc}")
    if errors:
        return errors, {}

    rattle_sdk = resolve_rattle_sdk(repo_root, env)
    antt_bin, antt_core_bin = find_antt_bins(rattle_sdk, env)

    with tempfile.TemporaryDirectory(prefix="vwasm-nonvacuity-") as td:
        tmp = Path(td)
        tree = tmp / "tree"
        cache = tmp / "cache"
        tree.mkdir()
        cache.mkdir()

        for sdk_sub in ("antt", "build", "compiler", "logic"):
            if (rattle_sdk / sdk_sub).exists():
                os.symlink(rattle_sdk / sdk_sub, tree / sdk_sub)
        if (rattle_sdk.parent / "x86-model").exists():
            os.symlink(rattle_sdk.parent / "x86-model", tree / "x86-model")
        elif (rattle_sdk / "x86-model").exists():
            os.symlink(rattle_sdk / "x86-model", tree / "x86-model")

        shutil.copytree(repo_root / "spec", tree / "spec")
        shutil.copytree(repo_root / "bricks/sockets", tree / "sockets")
        shutil.copytree(repo_root / "jit_proofs", tree / "jit_proofs")
        shutil.copytree(repo_root / "lemmas", tree / "lemmas")

        env_antt = env.copy()
        env_antt["ANTT_CACHE_DIR"] = str(cache)

        for lib_name in ("spec", "sockets", "jit_proofs", "lemmas"):
            cp = subprocess.run(
                [str(antt_bin), "check", "-j", str(jobs), str(tree / lib_name / "src")],
                env=env_antt,
                capture_output=True,
                text=True,
            )
            if cp.returncode != 0:
                return [
                    f"`antt check {lib_name}` failed (rc={cp.returncode}):\n{cp.stdout}\n{cp.stderr}"
                ], {}

        mounts = {
            "std": "../antt/lib",
            "native": "../antt/lib/native",
            "X86": "../compiler/backend/refinement/model/source/x86",
            "X86User": "../compiler/backend/refinement/model/source/x86-user",
            "RattleX86Words": "../compiler/backend/refinement/model/words",
            "RattleLemmas": "../compiler/lemmas",
            "RattleIntegers": "../logic/semantics/integers",
            "VerifiedWasmSpec": "../spec",
            "VerifiedWasmSockets": "../sockets",
            "VerifiedWasmJitProofs": "../jit_proofs",
            "VerifiedWasmLemmas": "../lemmas",
        }

        # (a) Trivial inhabitant MUST FAIL against updated contracts.
        triv_cache = tmp / "cache_trivial"
        shutil.copytree(cache, triv_cache)
        triv_pkg = tree / "trivial_check"
        (triv_pkg / "src").mkdir(parents=True)
        (triv_pkg / "antt-project.json").write_text(
            json.dumps(
                {
                    "name": "TrivialJitVacuityCheck",
                    "src": "src",
                    "mounts": mounts,
                    "native-extensions": ["nat", "char", "string"],
                },
                indent=2,
            )
            + "\n",
            encoding="utf-8",
        )
        shutil.copy2(triv_path, triv_pkg / "src/TrivialJitInhabitant.antt")
        (triv_pkg / "src/Lib.antt").write_text("pub mod TrivialJitInhabitant\n", encoding="utf-8")

        env_triv = env.copy()
        env_triv["ANTT_CACHE_DIR"] = str(triv_cache)
        triv_cp = subprocess.run(
            [str(antt_bin), "check", "-j", str(jobs), str(triv_pkg / "src")],
            env=env_triv,
            capture_output=True,
            text=True,
        )
        if triv_cp.returncode == 0:
            return [
                "VACUITY FAILURE: `verifier/nonvacuity/TrivialJitInhabitant.antt` unexpectedly "
                f"PASSED `antt check`!\n{triv_cp.stdout}\n{triv_cp.stderr}"
            ], {}

        # (b) + (c) Three mutant refutations + whole-function witness MUST PASS both kernels.
        nv_pkg = tree / "nonvacuity_check"
        (nv_pkg / "src").mkdir(parents=True)
        (nv_pkg / "antt-project.json").write_text(
            json.dumps(
                {
                    "name": "NonVacuityCheck",
                    "src": "src",
                    "mounts": mounts,
                    "native-extensions": ["nat", "char", "string"],
                },
                indent=2,
            )
            + "\n",
            encoding="utf-8",
        )
        shutil.copy2(mut_path, nv_pkg / "src/MutantRefutations.antt")
        shutil.copy2(wit_path, nv_pkg / "src/AddFuncWitness.antt")
        (nv_pkg / "src/VerifyNonVacuityPins.antt").write_text(VERIFY_PINS_ANTT, encoding="utf-8")
        (nv_pkg / "src/Lib.antt").write_text(
            "pub mod MutantRefutations\npub mod AddFuncWitness\npub mod VerifyNonVacuityPins\n",
            encoding="utf-8",
        )

        nv_cp = subprocess.run(
            [str(antt_bin), "check", "-j", str(jobs), str(nv_pkg / "src")],
            env=env_antt,
            capture_output=True,
            text=True,
        )
        if nv_cp.returncode != 0:
            return [
                f"`antt check NonVacuityCheck` failed (rc={nv_cp.returncode}):\n{nv_cp.stdout}\n{nv_cp.stderr}"
            ], {}
        if "with holes" in nv_cp.stdout and "0 with holes" not in nv_cp.stdout:
            return [f"`NonVacuityCheck` contains proof holes:\n{nv_cp.stdout}"], {}

        pins = [
            "NonVacuityCheck.VerifyNonVacuityPins.pin_mutant1",
            "NonVacuityCheck.VerifyNonVacuityPins.pin_mutant2",
            "NonVacuityCheck.VerifyNonVacuityPins.pin_mutant3",
            "NonVacuityCheck.VerifyNonVacuityPins.pin_add_func_witness",
            "NonVacuityCheck.VerifyNonVacuityPins.pin_linux_wx_runner",
        ]
        core_cmd = [
            str(antt_core_bin),
            "--kernel",
            "both",
            "-j",
            str(jobs),
            "--allow-native-ext",
            "nat,char,string",
        ]
        for sym in pins:
            core_cmd.extend(["--show", sym])
        core_cmd.append(str(cache))

        core_cp = subprocess.run(
            core_cmd,
            env=env,
            capture_output=True,
            text=True,
        )
        out = core_cp.stdout
        if core_cp.returncode != 0 or "passed" not in out:
            return [
                f"`antt-core --kernel both` failed on NonVacuityCheck (rc={core_cp.returncode}):\n"
                f"{out}\n{core_cp.stderr}"
            ], {}

        required_tokens = [
            "NonVacuityCheck.VerifyNonVacuityPins.pin_mutant1",
            "NonVacuityCheck.VerifyNonVacuityPins.pin_mutant2",
            "NonVacuityCheck.VerifyNonVacuityPins.pin_mutant3",
            "NonVacuityCheck.VerifyNonVacuityPins.pin_add_func_witness",
            "NonVacuityCheck.VerifyNonVacuityPins.pin_linux_wx_runner",
            "VerifiedWasmSockets.Sockets.Stage3RegAlu32Socket",
            "VerifiedWasmSockets.Sockets.Stage3MemLoad32Socket",
            "VerifiedWasmSockets.Sockets.Stage3BranchLoweringSocket",
            "VerifiedWasmSockets.Sockets.Stage3CompiledFuncSocket",
            "VerifiedWasmSockets.Sockets.Stage3LinuxWxRunnerSocket",
            "Prim.⊥",
        ]
        for tok in required_tokens:
            if tok not in out:
                return [
                    f"Dual-kernel `antt-core --show` output missing expected kernel symbol `{tok}`:\n{out}"
                ], {}
        if out.count("axioms: none") < 5:
            return [
                f"Expected `axioms: none` on all 4 pinned non-vacuity theorems in `antt-core --show`:\n{out}"
            ], {}

    elapsed = round(time.monotonic() - t0, 3)
    meta = {
        "passed": True,
        "trivial_inhabitant_rejected_rc": triv_cp.returncode,
        "mutant_refutations_verified": [
            "mutant1_i32_add_as_sub_refuted",
            "mutant2_load32_without_sfi_guard_refuted",
            "mutant3_branch_wrong_target_disp_refuted",
        ],
        "satisfiability_witness_verified": "proved_add_func_witness",
        "kernel_mode": "both",
        "axioms": 0,
        "elapsed_sec": elapsed,
    }
    return [], meta


def main() -> int:
    ap = argparse.ArgumentParser(description="Run dual-kernel AnTT non-vacuity checks.")
    ap.add_argument(
        "--repo-root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Path to verified-wasm repository root.",
    )
    ap.add_argument("-j", "--jobs", type=int, default=4, help="Parallelism for antt / antt-core.")
    args = ap.parse_args()

    errs, meta = run_nonvacuity_suite(args.repo_root.resolve(), jobs=args.jobs)
    if errs:
        for e in errs:
            print(f"[NON-VACUITY FAIL] {e}", file=sys.stderr)
        return 1

    print(
        "[NON-VACUITY PASS] Dual-kernel AnTT (`antt` + `antt-core --kernel both`) verified:\n"
        f"  1. TrivialJitInhabitant.antt REJECTED (rc={meta['trivial_inhabitant_rejected_rc']})\n"
        "  2. MutantRefutations.antt (3 `-> Prim.⊥` lowerings) PASSED (`axioms: none`)\n"
        "  3. AddFuncWitness.antt (`Stage3CompiledFuncSocket add_i32_module 0`) PASSED (`axioms: none`)\n"
        f"  Elapsed: {meta['elapsed_sec']}s"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
