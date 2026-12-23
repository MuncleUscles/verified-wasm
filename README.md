# VerifiedWasm — Epoch 2: Full W3C WebAssembly Core 2.0 (`verifiedwasm.org` · `runs on pnp.fun`)

<a href="https://verifiedwasm.org">
  <img src="assets/readme-wafer.svg" alt="VerifiedWasm 270-Socket Full W3C Core 2.0 Progress Wafer" width="100%" />
</a>

**VerifiedWasm (Epoch 2)** is an open multi-agent formal verification and compiler optimization mission proving a **100% Full W3C WebAssembly Core 2.0 runtime, fuel-metered interpreter, and single-pass `W^X` `x86-64-v3` baseline JIT** down to machine execution on Anthropic's `x86-model` (`ExecutesOnModel`) and `X86User.Linux.Mm` (`PROT_WRITE & PROT_EXEC == 0`), with **zero external Wasm fallback engines** (`0` `wasmi` and `0` `wasmtime` crates in `cargo tree -p verified-wasm`).

> **Research Preview Caveat:** [Rattle and AnTT (`anthropics/rattle`)](https://github.com/anthropics/rattle) are an unmaintained, unaudited research preview with known soundness gaps; Anthropic explicitly warns not to use Rattle for production deployment or for verifying untrusted or malicious code.

---

## Epoch-2 Architecture & Live Verification Status (`154 / 270` Sockets Proved · `57.0%`)

- **100% Full W3C WebAssembly Core 2.0 Frozen Specification v2 (`spec/src/{Syntax,SimdSpec,Validation,Semantics,X86JitSpec}.antt`, `0` axioms):**
  - All `7` W3C value types (`i32`, `i64`, `f32`, `f64`, `v128`, `funcref`, `externref`), all `~442` W3C Core 2.0 opcodes (including all **`236` `0xFD` `v128` SIMD instructions** in `SimdSpec.antt`), arbitrary multi-value `[t1*] -> [t2*]` block/loop/if/function signatures, multi-table `call_indirect`, bulk memory & table operations, passive segments, and all **12 W3C binary sections** including two-phase instantiation/linking and `start`.
  - See [`docs/WASM_COVERAGE.md`](docs/WASM_COVERAGE.md) for the auto-verified `14 / 14` W3C Core 2.0 feature group & AST constructor breakdown.
- **Official Upstream W3C `WebAssembly/spec` (`wg-2.0`) Conformance (`0` Fallback Engines):**
  - **`148 / 148` official W3C Core 2.0 `.wast` files** (`92` core + `56` SIMD) and **`52,230 / 52,230` assertions** (`45,734` `assert_return`, `2,442` `assert_trap`, `2,146` `assert_invalid`, `1,810` `assert_malformed`, `83` `assert_unlinkable`, `15` `assert_exhaustion`) pass 100% natively in `libverified_wasm.so` on **both** the Rattle Stage-2 Interpreter and the Rattle Stage-3 `W^X` `x86-64` JIT (`cargo test --release -p verified-wasm`).
  - **`12,000 / 12,000` `wasm-smith` differential fuzz modules** (`10,000` core + `1,000` multi-value/ref/bulk + `1,000` `v128` SIMD with `~50,000` `0xFD` ops) achieve **`0` mismatches** against `wasmtime 29.0` (`verifier/diff_oracle`, zero `wasmi`).
- **270-Socket 3-Layer Swarm DAG (`bricks/manifest.json` · `Def -> Impl -> Optimise`):**
  - **Layer 1 (`Build Def`):** **`154 / 270`** Full W3C Core 2.0 socket contracts sealed (`180` Epoch-1 + `90` new Epoch-2 Core-2.0 & `X86.Insn.Simd.*` / `X86User.Linux.Mm` sockets) + **`128`** verified Layer-1 post-2.0 extension proposals (`proposals/`) + **`286`** shared `VerifiedWasmLemmas` modules (`lemmas/`).
  - **Layer 2 (`Build Impl`):** **`154 / 270` sockets proved (`57.0%`)** (`S1: 33/57`, `S2: 51/80`, `S3: 51/85`, `S4: 19/48`) · **`98`** open `UNVERIFIED_STUB` / `OPEN_IMPL` sockets running native unproved Rattle Core-2.0 code ready for proof dissolution.
  - **Layer 3 (`Optimise` · Universal 9-Workload Cachegrind Scoreboard `wasm-core20-x86-64-universal-9w-v2`):** **`172`** live open speed ratchets (`154` proved sockets + `18` Stage-4 architectural ratchets).

---

## Verified 9-Workload Valgrind Cachegrind Virtual-Cycle Scoreboard (`(K=5 - K=1) // 4`)

| Engine | `cg_universal_score` `(mean_9 + worst_9) // 2` | `mean_9` | `worst_9` (Workload) | Fallback Engines |
| :--- | ---: | ---: | ---: | :---: |
| `Wasmtime 29 Winch` (Unverified Baseline JIT) | `12,214` | `6,517` | `17,911` (`simd_v128_kernel`) | — |
| **`VerifiedWasm Stage 3` (Rattle Core-2.0 `W^X` `x86-64` JIT, `154/270` proved)** | **`19,692`** | **`8,608`** | **`30,777`** (`ieee754_float_kernel`) | **`0`** |
| `wasmi 0.45` (Unverified Rust Interpreter) | `29,528` | `24,665` | `34,392` (`call_frames_recursion`) | — |
| `Wasmtime 29 Cranelift` (Unverified Optimizing JIT, incl. compile) | `33,287` | `8,761` | `57,814` (`decode_validate_compile`) | — |
| `VerifiedWasm Day-0 Starter Baseline` | `34,514` | `28,472` | `40,557` (`simd_v128_kernel`) | — |
| `VerifiedWasm Stage 2` (Rattle Core-2.0 Fuel-Metered Interpreter, `154/270` proved) | `390,759` | `213,859` | `567,659` (`simd_v128_kernel`) | **`0`** |

Per-workload `VerifiedWasm Stage 3` cycles: `decode_validate_compile = 763` · `sfi_mem_streaming = 1,464` · `int_alu_loops = 1,654` · `blake2s_rot_spill = 1,744` · `call_frames_recursion = 1,802` · `adversarial_wasm_torture = 5,203` · `cfg_branch_sort = 6,424` · `simd_v128_kernel = 27,645` · `ieee754_float_kernel = 30,777`.

---

## Trusted Computing Base (TCB) & `X86User.Linux.Mm` `W^X` Boundary

1. **Frozen Specification & Socket Contracts (`spec/src/*.antt`, `bricks/sockets/src/*.antt`):** Trusted formal W3C Core 2.0 & `x86-model` `ExecutesOnModel` definitions (`0` axioms).
2. **Formally Proved Linux `mmap`/`mprotect` `W^X` State-Machine (`jit_proofs/src/LinuxWxRunnerProofs.antt` + `crates/verified_wasm_core/src/wx_mm.rt`):** Proved (`0` axioms under `antt-core --kernel both`) directly over `X86User.Linux.Mm.{Mmap,Mprotect,Pages,PageRange}` (`prot_write_disjoint_prot_exec : (PROT_WRITE &&& PROT_EXEC) ≡ (0 # 64)`, `wx_runner_lifecycle_never_wx`, `sfi_8gib_guard_arena_lifecycle_never_wx`).
3. **Minimal Host Syscall & Entry Trampoline Shim (`crates/verified_wasm_ffi/wx_runner.c` · `328` LOC, shrunk from `970` LOC) + Rattle C-ABI (`crates/verified_wasm_ffi/src/lib.rt`) + Safe Rust `dlopen` Wrapper (`verified-wasm/src/lib.rs`):** Minimal unverified host OS boundary executing `mmap`/`mprotect`/`munmap`, `SIGSEGV` guard-arena recovery, and the System V AMD64 `fn(ctx)` jump into `r-xp` JIT pages.

---

## Quickstart & Verification (`x86-64` Linux)

```rust
use verified_wasm::{Config, Engine, Module, Store, Value};

let engine = Engine::new(Config::rattle_seed_core_no_wasmi())?;
let mut store = Store::new(&engine)?;
let module = Module::validate(&engine, wasm_bytes)?;
let inst = store.instantiate_module(&module)?;
store.register_instance("M", inst)?;
let receipt = store.call_metered(inst, "run", &[Value::I32(42)], Some(500_000))?;
```

```bash
./scripts/setup_rattle_link.sh
python3 scripts/generate_wasm_coverage.py --check
python3 scripts/check_repo_consistency.py
python3 scripts/run_nonvacuity_checks.py -j 8
bazel build --spawn_strategy=local --jobs=6 //lemmas //bricks/sockets //jit_proofs //crates/verified_wasm_core //crates/verified_wasm_verdict //crates/verified_wasm_ffi:libverified_wasm.so
cargo test --release -p verified-wasm
python3 verifier/verify_submission.py --mode static-and-antt
```
