//! Deterministic Universal 9-Workload Speed Ratchet Harness (`ratchet_runner`).
//!
//! Implements the `rattle-json` Stage-2 realism architecture for W3C WebAssembly:
//!   1. Algebraic `(K=5 - K=1) // 4` Cachegrind 13-counter virtual-cycle isolation (`--workload <slug> --reps <K> --salt <salt>`),
//!      performing all `.wasm` binary prep, 8-slot per-rep input generation, and 1 distinct warmup parity check
//!      BEFORE `0..K` (with zero dependence on `K`) so 100% of glibc/Rust startup and one-time fixture setup
//!      cancels with `±0` bit-exact Cachegrind determinism.
//!   2. Per-rep `splitmix64(base_salt ^ (rep * GOLDEN))` input re-seeding inside `0..K`: `rep 0` cancels `K=1`
//!      algebraically while `reps 1..4` execute 4 distinct salted inputs (defeating memoization, bytecode caching,
//!      and already-sorted array reuse).
//!   3. 8 orthogonal W3C WebAssembly workloads (`int_alu_loops`, `call_frames_recursion`,
//!      `sfi_mem_streaming`, `blake2s_rot_spill`, `cfg_branch_sort`, `ieee754_float_kernel`,
//!      `simd_v128_kernel`, `decode_validate_compile`) verified on EVERY rep `0..K` against
//!      independent pure-Rust reference implementations (never trusting Stage 2 as a self-oracle).
//!   4. 32 runtime-salted withheld Wasm modules (`--workload withheld`) verified across both
//!      Stage 2 Rattle Seed Interpreter and Stage 3 Rattle Seed `W^X` x86-64 JIT (value + fuel + memory parity).
//!   5. Head-to-head Boss Line engine support (`--engine verified_jit|verified_interp|wasmi|wasmtime_winch|wasmtime_cranelift`)
//!      inside the exact same binary & harness.

use serde::Serialize;
use std::collections::BTreeMap;
use std::env;
use std::hint::black_box;
use verified_wasm::perf_counter::{
    UserInsnCounter, median_u64, pin_current_thread_to_core, rdtsc_cycles,
};
use verified_wasm::workloads::{
    WAT_CALL_FRAMES_RECURSION, WAT_CFG_BR_TABLE, WAT_CFG_SHELLSORT, WAT_IEEE754_FLOAT_KERNEL,
    WAT_INT_ALU_LOOPS, WAT_SFI_MEM_STREAMING, WAT_SIMD_V128_KERNEL, WORKLOAD_SLUGS,
    build_salted_compile_bundle, build_wat_adversarial_wasm_torture, build_wat_blake2s_rot_spill,
    reference_adversarial_wasm_torture, reference_call_frames_recursion,
    reference_cfg_branch_sort, reference_ieee754_float_kernel, reference_int_alu_loops,
    reference_sfi_mem_streaming, reference_simd_v128_kernel, rep_salt, splitmix64,
};
use verified_wasm::{Config, Engine, Error, ExecMode, Instance, Module, Trap, Value};

const CALL_FUEL: u64 = 10_000_000;
const NUM_REP_SLOTS: usize = 8;

/// Stateless deterministic override of weak `getrandom@GLIBC_2.25` inside the `ratchet_runner`
/// benchmark executable so `std::collections::HashMap` (`RandomState`) inside third-party cold
/// parser/fallback dependencies (`wast`, `wasmi`, `wasmtime`) executes identically across `{K=1, K=3, K=5}`
/// OS processes (`±0` bit-exact 13-counter Cachegrind determinism). All adversarial randomness in
/// `ratchet_runner` enters explicitly via the verifier-supplied 64-bit `--salt` CLI parameter.
///
/// # Safety
/// Writes up to `buflen` bytes into `buf` when `buf` is non-null.
#[cfg(target_os = "linux")]
#[no_mangle]
pub unsafe extern "C" fn getrandom(
    buf: *mut libc::c_void,
    buflen: libc::size_t,
    _flags: libc::c_uint,
) -> libc::ssize_t {
    if buf.is_null() && buflen > 0 {
        return -1;
    }
    let out = if buflen == 0 {
        &mut [][..]
    } else {
        std::slice::from_raw_parts_mut(buf as *mut u8, buflen)
    };
    let mut s = 0x9E37_79B9_7F4A_7C15u64 ^ (buflen as u64);
    for (i, byte) in out.iter_mut().enumerate() {
        s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = splitmix64(s);
        *byte = (z >> ((i & 7) * 8)) as u8;
    }
    buflen as libc::ssize_t
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EngineKind {
    VerifiedJit,
    VerifiedInterp,
    #[cfg(feature = "bench-engines")]
    Wasmi,
    #[cfg(feature = "bench-engines")]
    WasmtimeWinch,
    #[cfg(feature = "bench-engines")]
    WasmtimeCranelift,
}

impl EngineKind {
    fn parse(raw: &str) -> Self {
        match raw {
            "verified_jit" | "jit" => Self::VerifiedJit,
            "verified_interp" | "interp" => Self::VerifiedInterp,
            #[cfg(feature = "bench-engines")]
            "wasmi" => Self::Wasmi,
            #[cfg(feature = "bench-engines")]
            "wasmtime_winch" | "winch" => Self::WasmtimeWinch,
            #[cfg(feature = "bench-engines")]
            "wasmtime_cranelift" | "cranelift" => Self::WasmtimeCranelift,
            _ => panic!(
                "Unsupported --engine `{raw}` (enable `--features bench-engines` for wasmtime)"
            ),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::VerifiedJit => "verified_jit",
            Self::VerifiedInterp => "verified_interp",
            #[cfg(feature = "bench-engines")]
            Self::Wasmi => "wasmi",
            #[cfg(feature = "bench-engines")]
            Self::WasmtimeWinch => "wasmtime_winch",
            #[cfg(feature = "bench-engines")]
            Self::WasmtimeCranelift => "wasmtime_cranelift",
        }
    }
}

#[derive(Serialize)]
struct SingleWorkloadReceipt {
    workload: String,
    engine: &'static str,
    reps: usize,
    proved_core: bool,
    winch_scalar_simd_fallback: bool,
    digest: String,
    salted_withheld_verified: usize,
}

#[derive(Serialize)]
struct PmuWorkloadTelemetry {
    retired_insns: Option<u64>,
    median_cycles: u64,
    work_units: u64,
    normalized_score: u64,
    proved_core: bool,
}

#[derive(Serialize)]
struct RatchetRunReport {
    public_workloads_verified: usize,
    salted_withheld_verified: usize,
    pmu_available: bool,
    universal_score: u64,
    mean_9: u64,
    worst_9: u64,
    worst_workload: String,
    workloads: BTreeMap<String, PmuWorkloadTelemetry>,
    jit_retired_insns: Option<u64>,
    jit_median_cycles: u64,
    interp_retired_insns: Option<u64>,
    interp_median_cycles: u64,
}

const BLAKE2S_IV: [u32; 8] = [
    0x6A09_E667,
    0xBB67_AE85,
    0x3C6E_F372,
    0xA54F_F53A,
    0x510E_527F,
    0x9B05_688C,
    0x1F83_D9AB,
    0x5BE0_CD19,
];

const BLAKE2S_SIGMA: [[usize; 16]; 10] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
];

#[inline]
fn blake2s_g(v: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize, x: u32, y: u32) {
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(12);
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
    v[d] = (v[d] ^ v[a]).rotate_right(8);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(7);
}

fn blake2s_compress(h: &mut [u32; 8], block: &[u8; 64], t0: u32, is_last: bool) {
    let mut m = [0u32; 16];
    for (idx, word) in m.iter_mut().enumerate() {
        let base = idx * 4;
        *word = u32::from_le_bytes([
            block[base],
            block[base + 1],
            block[base + 2],
            block[base + 3],
        ]);
    }
    let mut v = [0u32; 16];
    v[..8].copy_from_slice(h);
    v[8..16].copy_from_slice(&BLAKE2S_IV);
    v[12] ^= t0;
    if is_last {
        v[14] ^= 0xFFFF_FFFF;
    }
    for s in &BLAKE2S_SIGMA {
        blake2s_g(&mut v, 0, 4, 8, 12, m[s[0]], m[s[1]]);
        blake2s_g(&mut v, 1, 5, 9, 13, m[s[2]], m[s[3]]);
        blake2s_g(&mut v, 2, 6, 10, 14, m[s[4]], m[s[5]]);
        blake2s_g(&mut v, 3, 7, 11, 15, m[s[6]], m[s[7]]);
        blake2s_g(&mut v, 0, 5, 10, 15, m[s[8]], m[s[9]]);
        blake2s_g(&mut v, 1, 6, 11, 12, m[s[10]], m[s[11]]);
        blake2s_g(&mut v, 2, 7, 8, 13, m[s[12]], m[s[13]]);
        blake2s_g(&mut v, 3, 4, 9, 14, m[s[14]], m[s[15]]);
    }
    for i in 0..8 {
        h[i] ^= v[i] ^ v[i + 8];
    }
}

fn reference_blake2s_256(data: &[u8]) -> [u8; 32] {
    let mut h = BLAKE2S_IV;
    h[0] ^= 0x0101_0020;
    let mut off = 0usize;
    let mut rem = data.len();
    while rem > 64 {
        let mut blk = [0u8; 64];
        blk.copy_from_slice(&data[off..off + 64]);
        off += 64;
        rem -= 64;
        blake2s_compress(&mut h, &blk, off as u32, false);
    }
    let mut final_blk = [0u8; 64];
    final_blk[..rem].copy_from_slice(&data[off..off + rem]);
    blake2s_compress(&mut h, &final_blk, data.len() as u32, true);
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_le_bytes());
    }
    out
}

fn reference_withheld_loop(arg: i32, c1: i32, c2: i32, sh: u32, iters: i32) -> (i32, Vec<u8>) {
    let mut acc = arg;
    let byte_len = (iters as usize) * 4;
    let mut mem = vec![0u8; byte_len];
    for i in 0..iters {
        let step = (acc.wrapping_add(c1) as u32).rotate_left(sh) as i32;
        acc = step ^ i.wrapping_mul(c2);
        if (i & 1) == 1 {
            acc = acc.wrapping_sub((c1 ^ c2) & 0x7FFF);
        }
        let base = (i as usize) * 4;
        mem[base..base + 4].copy_from_slice(&acc.to_le_bytes());
    }
    (acc, mem)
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
    splitmix64(h)
}

fn make_salted_bytes(salt: u64, len: usize) -> Vec<u8> {
    let mut s = salt ^ 0x9E37_79B9_7F4A_7C15;
    let mut out = vec![0u8; len];
    for chunk in out.chunks_mut(8) {
        s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let bytes = splitmix64(s).to_le_bytes();
        for (i, b) in chunk.iter_mut().enumerate() {
            *b = bytes[i];
        }
    }
    out
}

fn make_salted_i32s(salt: u64, count: usize) -> (Vec<i32>, Vec<u8>) {
    let raw = make_salted_bytes(salt ^ 0x517C_C1B7_2722_0A95, count * 4);
    let mut vals = Vec::with_capacity(count);
    let mut bytes = Vec::with_capacity(count * 4);
    for chunk in raw.chunks_exact(4) {
        let v = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) >> 2;
        vals.push(v);
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    (vals, bytes)
}

fn make_salted_f64s(salt: u64, count: usize) -> (Vec<f64>, Vec<u8>) {
    let raw = make_salted_bytes(salt ^ 0x27D4_EB2F_1656_67C5, count * 8);
    let mut vals = Vec::with_capacity(count);
    let mut bytes = Vec::with_capacity(count * 8);
    for chunk in raw.chunks_exact(8) {
        let u = u64::from_le_bytes(chunk.try_into().unwrap());
        let frac = ((u & 4095) as f64) / 1024.0;
        let x = 0.5 + frac;
        vals.push(x);
        bytes.extend_from_slice(&x.to_bits().to_le_bytes());
    }
    (vals, bytes)
}

fn verify_32_salted_withheld_modules(salt: u64) -> usize {
    let eng = Engine::new(Config::rattle_seed_core_no_wasmi()).expect("strict VerifiedWasm engine");
    let mut s = salt ^ 0x9E37_79B9_7F4A_7C15;
    for k in 0..32u64 {
        s = splitmix64(s.wrapping_add(k + 1));
        let c1 = ((s & 0x7FFF) as i32) + 8_191;
        let c2 = (((s >> 16) & 0x7FFF) as i32) + 4_099;
        let sh = (((s >> 32) & 15) as u32) + 1;
        let iters = 19 + ((k as i32) % 17) * 2;
        let arg = ((s >> 40) as i32) ^ ((k as i32) * 131);
        let sub_const = (c1 ^ c2) & 0x7FFF;
        let (expected_out, expected_mem) = reference_withheld_loop(arg, c1, c2, sh, iters);
        let wat_src = format!(
            r#"(module
              (memory (export "memory") 1 2)
              (func (export "run") (param $x i32) (result i32)
                (local $i i32) (local $acc i32)
                (local.set $acc (local.get $x))
                (block $done
                  (loop $lp
                    (br_if $done (i32.ge_u (local.get $i) (i32.const {iters})))
                    (local.set $acc
                      (i32.xor
                        (i32.rotl (i32.add (local.get $acc) (i32.const {c1})) (i32.const {sh}))
                        (i32.mul (local.get $i) (i32.const {c2}))
                      )
                    )
                    (if (i32.and (local.get $i) (i32.const 1))
                      (then
                        (local.set $acc (i32.sub (local.get $acc) (i32.const {sub_const})))
                      )
                    )
                    (i32.store (i32.shl (local.get $i) (i32.const 2)) (local.get $acc))
                    (local.set $i (i32.add (local.get $i) (i32.const 1)))
                    (br $lp)
                  )
                )
                (local.get $acc)
              )
            )"#
        );
        let wbytes = wat::parse_str(&wat_src).unwrap();
        let m = Module::validate(&eng, &wbytes).unwrap();
        assert!(m.is_proved_core());
        let mut inst = Instance::instantiate(&m).unwrap();
        let mlen = expected_mem.len();

        inst.write_memory(0, &vec![0u8; mlen]).unwrap();
        let ri = inst
            .call_metered_with_mode("run", &[Value::I32(arg)], 500_000, ExecMode::Interpreter)
            .unwrap();
        assert!(ri.executed_by_proved_core);
        assert_eq!(ri.value, Some(Value::I32(expected_out)));
        assert_eq!(inst.read_memory(0, mlen).unwrap(), expected_mem);

        inst.write_memory(0, &vec![0u8; mlen]).unwrap();
        let rj = inst
            .call_metered_with_mode("run", &[Value::I32(arg)], 500_000, ExecMode::VerifiedJit)
            .unwrap();
        assert_eq!(
            ri, rj,
            "Stage 2 vs Stage 3 parity mismatch on withheld module #{k}"
        );
        assert_eq!(inst.read_memory(0, mlen).unwrap(), expected_mem);
    }
    32
}

struct PreparedVerifiedModule {
    wasm_bytes: Vec<u8>,
    proved_mod: Option<Module>,
    proved_inst: Option<(Instance, ExecMode)>,
    unverified_stub_mod: Option<Module>,
    expected_slot_receipts: Vec<Option<(Value, u64)>>,
}

impl PreparedVerifiedModule {
    fn prepare(wasm_bytes: &[u8], preferred_mode: ExecMode) -> Self {
        let strict_cfg = Config {
            exec_mode: preferred_mode,
            ..Config::rattle_seed_core_no_wasmi()
        };
        let strict_eng = Engine::new(strict_cfg).expect("strict VerifiedWasm engine");
        match Module::validate(&strict_eng, wasm_bytes) {
            Ok(m) => {
                let inst = Instance::instantiate(&m).expect("ProvedCore instantiate");
                let has_jit = !inst.jit_machine_code().unwrap_or_default().is_empty();
                let effective_mode = match preferred_mode {
                    ExecMode::VerifiedJit if has_jit => ExecMode::VerifiedJit,
                    _ => ExecMode::Interpreter,
                };
                Self {
                    wasm_bytes: wasm_bytes.to_vec(),
                    proved_mod: Some(m),
                    proved_inst: Some((inst, effective_mode)),
                    unverified_stub_mod: None,
                    expected_slot_receipts: vec![None; NUM_REP_SLOTS + 1],
                }
            }
            Err(Error::UnverifiedSocketDisabled { .. }) => {
                let theseus_eng =
                    Engine::new(Config::ship_of_theseus_full_w3c()).expect("theseus engine");
                let stub_mod = Module::validate(&theseus_eng, wasm_bytes)
                    .expect("Ship-of-Theseus module validate");
                Self {
                    wasm_bytes: wasm_bytes.to_vec(),
                    proved_mod: None,
                    proved_inst: None,
                    unverified_stub_mod: Some(stub_mod),
                    expected_slot_receipts: vec![None; NUM_REP_SLOTS + 1],
                }
            }
            Err(e) => panic!("Module validation failed unexpectedly: {e:?}"),
        }
    }

    fn calibrate_slots<'a, F>(&mut self, export: &str, mut slot_input: F)
    where
        F: FnMut(usize) -> (Option<(u32, &'a [u8])>, Vec<Value>),
    {
        if self.proved_mod.is_some() {
            let mut stage2_open_stub = false;
            {
                let pmod = self.proved_mod.as_ref().unwrap();
                let mut interp_inst = Instance::instantiate(pmod).expect("ProvedCore Stage-2 instantiate");
                for slot_idx in 0..=NUM_REP_SLOTS {
                    let (mem_write, args) = slot_input(slot_idx);
                    if let Some((off, bytes)) = mem_write {
                        interp_inst.write_memory(off, bytes).unwrap();
                    }
                    match interp_inst.call_metered_with_mode(export, &args, CALL_FUEL, ExecMode::Interpreter) {
                        Ok(irec) => {
                            assert!(
                                irec.trap.is_none(),
                                "Unexpected Stage-2 calibration trap on {export}: {:?}",
                                irec.trap
                            );
                            assert!(irec.executed_by_proved_core);
                            assert!(
                                irec.fuel_consumed > 0,
                                "Stage-2 Interpreter must consume > 0 fuel on {export}"
                            );
                            let val = irec.value.expect("expected Stage-2 return value");
                            self.expected_slot_receipts[slot_idx] = Some((val, irec.fuel_consumed));
                        }
                        Err(Error::UnverifiedSocketDisabled { .. }) => {
                            stage2_open_stub = true;
                            break;
                        }
                        Err(e) => panic!("Stage-2 calibration failed on {export}: {e:?}"),
                    }
                }
            }
            if stage2_open_stub {
                let theseus_eng =
                    Engine::new(Config::ship_of_theseus_full_w3c()).expect("theseus engine");
                let stub_mod = Module::validate(&theseus_eng, &self.wasm_bytes)
                    .expect("Ship-of-Theseus module validate");
                self.proved_mod = None;
                self.proved_inst = None;
                self.unverified_stub_mod = Some(stub_mod);
                self.expected_slot_receipts.fill(None);
            } else if let Some((_, mode)) = self.proved_inst {
                if mode == ExecMode::VerifiedJit {
                    let pmod = self.proved_mod.as_ref().unwrap();
                    let (mem_write, args) = slot_input(NUM_REP_SLOTS);
                    let (_, exp_fuel) = self.expected_slot_receipts[NUM_REP_SLOTS]
                        .expect("calibrated slot receipt");
                    let mut bound_jit =
                        Instance::instantiate(pmod).expect("ProvedCore JIT boundary instantiate");
                    if let Some((off, bytes)) = mem_write {
                        bound_jit.write_memory(off, bytes).unwrap();
                    }
                    match bound_jit.call_metered_with_mode(
                        export,
                        &args,
                        exp_fuel - 1,
                        ExecMode::VerifiedJit,
                    ) {
                        Ok(brec) => {
                            assert!(
                                brec.executed_by_proved_core,
                                "Pre-loop JIT fuel-boundary check fell back from ProvedCore on {export}"
                            );
                            assert_eq!(
                                brec.trap,
                                Some(Trap::OutOfFuel),
                                "Pre-loop JIT fuel-boundary check (fuel_limit = expected - 1) failed to trap with OutOfFuel on {export}: {brec:?}"
                            );
                        }
                        Err(Error::UnverifiedSocketDisabled { .. }) => {
                            if let Some((_, ref mut eff_mode)) = self.proved_inst {
                                *eff_mode = ExecMode::Interpreter;
                            }
                        }
                        Err(e) => panic!("Pre-loop JIT boundary check failed on {export}: {e:?}"),
                    }
                }
            }
        }

        if let Some(ref stub_mod) = self.unverified_stub_mod {
            for slot_idx in 0..=NUM_REP_SLOTS {
                let (mem_write, args) = slot_input(slot_idx);
                let mut inst = Instance::instantiate(stub_mod).unwrap();
                if let Some((off, bytes)) = mem_write {
                    inst.write_memory(off, bytes).unwrap();
                }
                let rec = inst
                    .call_metered_with_mode(export, &args, CALL_FUEL, ExecMode::Interpreter)
                    .unwrap();
                assert!(rec.trap.is_none());
                assert!(rec.fuel_consumed > 0);
                self.expected_slot_receipts[slot_idx] =
                    Some((rec.value.expect("expected stub return value"), rec.fuel_consumed));
            }
        }
    }

    fn is_proved_core(&self) -> bool {
        self.proved_inst.is_some()
    }

    fn call_slot_with_mem_and_read(
        &mut self,
        slot_idx: usize,
        mem_write: Option<(u32, &[u8])>,
        export: &str,
        args: &[Value],
        read_slice: Option<(u32, usize)>,
    ) -> (Value, Option<Vec<u8>>) {
        let (exp_val, exp_fuel) = self.expected_slot_receipts[slot_idx]
            .expect("slot must be calibrated via Stage-2 Interpreter before timed loop");
        if let Some((ref mut inst, mode)) = self.proved_inst {
            if let Some((off, bytes)) = mem_write {
                inst.write_memory(off, bytes).unwrap();
            }
            let rec = inst
                .call_metered_with_mode(export, args, CALL_FUEL, mode)
                .unwrap();
            assert!(
                rec.trap.is_none(),
                "Unexpected trap on {export}: {:?}",
                rec.trap
            );
            assert!(rec.executed_by_proved_core);
            assert_eq!(
                rec.value,
                Some(exp_val),
                "Stage-2 vs Stage-3 return value divergence inside timed loop on {export}"
            );
            assert_eq!(
                rec.fuel_consumed, exp_fuel,
                "Stage-2 vs Stage-3 fuel_consumed divergence inside timed loop on {export} (expected {exp_fuel}, got {})",
                rec.fuel_consumed
            );
            let mem = read_slice.map(|(off, len)| inst.read_memory(off, len).unwrap());
            (exp_val, mem)
        } else {
            let stub_mod = self.unverified_stub_mod.as_ref().unwrap();
            let mut inst = Instance::instantiate(stub_mod).unwrap();
            if let Some((off, bytes)) = mem_write {
                inst.write_memory(off, bytes).unwrap();
            }
            let rec = inst
                .call_metered_with_mode(export, args, CALL_FUEL, ExecMode::Interpreter)
                .unwrap();
            assert!(
                rec.trap.is_none(),
                "Unexpected stub trap on {export}: {:?}",
                rec.trap
            );
            assert_eq!(rec.value, Some(exp_val));
            assert_eq!(rec.fuel_consumed, exp_fuel);
            let mem = read_slice.map(|(off, len)| inst.read_memory(off, len).unwrap());
            (exp_val, mem)
        }
    }
}

#[cfg(feature = "bench-engines")]
fn build_wasmi_bench_engine() -> wasmi::Engine {
    let mut cfg = wasmi::Config::default();
    cfg.consume_fuel(true);
    cfg.floats(true);
    cfg.wasm_simd(true);
    wasmi::Engine::new(&cfg)
}

#[cfg(feature = "bench-engines")]
fn build_wasmtime_bench_engine(winch: bool) -> wasmtime::Engine {
    let mut cfg = wasmtime::Config::new();
    cfg.consume_fuel(true);
    cfg.wasm_simd(true);
    if winch {
        cfg.strategy(wasmtime::Strategy::Winch);
    } else {
        cfg.strategy(wasmtime::Strategy::Cranelift);
        cfg.cranelift_opt_level(wasmtime::OptLevel::Speed);
    }
    wasmtime::Engine::new(&cfg).expect("wasmtime engine")
}

struct PreparedWorkload {
    proved_core: bool,
    winch_scalar_simd_fallback: bool,
    runner: Box<dyn FnMut(usize) -> u64>,
    post_check: Option<Box<dyn FnOnce()>>,
}

fn prepare_workload_runner(slug: &str, engine: EngineKind, base_salt: u64) -> PreparedWorkload {
    let slot_salt = |idx: usize| -> u64 {
        if idx < NUM_REP_SLOTS {
            rep_salt(base_salt, idx)
        } else {
            splitmix64(base_salt ^ 0xFFFF_FFFF_FFFF_FFFF)
        }
    };

    match slug {
        "int_alu_loops" => {
            let wasm = wat::parse_str(WAT_INT_ALU_LOOPS).unwrap();
            let rounds: u32 = 1_200;
            let slots: Vec<(u64, i64)> = (0..=NUM_REP_SLOTS)
                .map(|idx| {
                    let seed = slot_salt(idx) ^ 0xA5A5_5A5A_F0F0_0F0F;
                    (seed, reference_int_alu_loops(seed, rounds))
                })
                .collect();

            match engine {
                EngineKind::VerifiedJit | EngineKind::VerifiedInterp => {
                    let mode = if engine == EngineKind::VerifiedJit {
                        ExecMode::VerifiedJit
                    } else {
                        ExecMode::Interpreter
                    };
                    let mut prep = PreparedVerifiedModule::prepare(&wasm, mode);
                    prep.calibrate_slots("int_alu_loops", |idx| {
                        let (seed, _) = slots[idx];
                        (None, vec![Value::I64(seed as i64), Value::I32(rounds as i32)])
                    });
                    let proved = prep.is_proved_core();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (seed, expected) = slots[slot_idx];
                        let (v, _) = prep.call_slot_with_mem_and_read(
                            slot_idx,
                            None,
                            "int_alu_loops",
                            &[
                                Value::I64(black_box(seed as i64)),
                                Value::I32(black_box(rounds as i32)),
                            ],
                            None,
                        );
                        assert_eq!(v, Value::I64(expected));
                        expected as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: proved,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::Wasmi => {
                    let w_eng = build_wasmi_bench_engine();
                    let w_mod = wasmi::Module::new(&w_eng, &wasm).unwrap();
                    let mut store = wasmi::Store::new(&w_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmi::Linker::<()>::new(&w_eng)
                        .instantiate(&mut store, &w_mod)
                        .unwrap()
                        .start(&mut store)
                        .unwrap();
                    let func = inst
                        .get_typed_func::<(i64, i32), i64>(&store, "int_alu_loops")
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (seed, expected) = slots[slot_idx];
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func
                            .call(
                                &mut store,
                                (black_box(seed as i64), black_box(rounds as i32)),
                            )
                            .unwrap();
                        assert_eq!(got, expected);
                        got as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::WasmtimeWinch | EngineKind::WasmtimeCranelift => {
                    let wt_eng = build_wasmtime_bench_engine(engine == EngineKind::WasmtimeWinch);
                    let wt_mod = wasmtime::Module::new(&wt_eng, &wasm).unwrap();
                    let mut store = wasmtime::Store::new(&wt_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmtime::Instance::new(&mut store, &wt_mod, &[]).unwrap();
                    let func = inst
                        .get_typed_func::<(i64, i32), i64>(&mut store, "int_alu_loops")
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (seed, expected) = slots[slot_idx];
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func
                            .call(
                                &mut store,
                                (black_box(seed as i64), black_box(rounds as i32)),
                            )
                            .unwrap();
                        assert_eq!(got, expected);
                        got as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
            }
        }

        "call_frames_recursion" => {
            let wasm = wat::parse_str(WAT_CALL_FRAMES_RECURSION).unwrap();
            let slots: Vec<(i32, i32)> = (0..=NUM_REP_SLOTS)
                .map(|idx| {
                    let salt_lo = (slot_salt(idx) as i32) ^ 0x3C6E_F372;
                    (salt_lo, reference_call_frames_recursion(salt_lo))
                })
                .collect();

            match engine {
                EngineKind::VerifiedJit | EngineKind::VerifiedInterp => {
                    let mode = if engine == EngineKind::VerifiedJit {
                        ExecMode::VerifiedJit
                    } else {
                        ExecMode::Interpreter
                    };
                    let mut prep = PreparedVerifiedModule::prepare(&wasm, mode);
                    prep.calibrate_slots("call_frames_recursion", |idx| {
                        let (salt_lo, _) = slots[idx];
                        (None, vec![Value::I32(salt_lo)])
                    });
                    let proved = prep.is_proved_core();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (salt_lo, expected) = slots[slot_idx];
                        let (v, _) = prep.call_slot_with_mem_and_read(
                            slot_idx,
                            None,
                            "call_frames_recursion",
                            &[Value::I32(black_box(salt_lo))],
                            None,
                        );
                        assert_eq!(v, Value::I32(expected));
                        expected as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: proved,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::Wasmi => {
                    let w_eng = build_wasmi_bench_engine();
                    let w_mod = wasmi::Module::new(&w_eng, &wasm).unwrap();
                    let mut store = wasmi::Store::new(&w_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmi::Linker::<()>::new(&w_eng)
                        .instantiate(&mut store, &w_mod)
                        .unwrap()
                        .start(&mut store)
                        .unwrap();
                    let func = inst
                        .get_typed_func::<i32, i32>(&store, "call_frames_recursion")
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (salt_lo, expected) = slots[slot_idx];
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func.call(&mut store, black_box(salt_lo)).unwrap();
                        assert_eq!(got, expected);
                        got as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::WasmtimeWinch | EngineKind::WasmtimeCranelift => {
                    let wt_eng = build_wasmtime_bench_engine(engine == EngineKind::WasmtimeWinch);
                    let wt_mod = wasmtime::Module::new(&wt_eng, &wasm).unwrap();
                    let mut store = wasmtime::Store::new(&wt_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmtime::Instance::new(&mut store, &wt_mod, &[]).unwrap();
                    let func = inst
                        .get_typed_func::<i32, i32>(&mut store, "call_frames_recursion")
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (salt_lo, expected) = slots[slot_idx];
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func.call(&mut store, black_box(salt_lo)).unwrap();
                        assert_eq!(got, expected);
                        got as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
            }
        }

        "sfi_mem_streaming" => {
            let wasm = wat::parse_str(WAT_SFI_MEM_STREAMING).unwrap();
            let slots: Vec<(Vec<u8>, i32, [u8; 16])> = (0..=NUM_REP_SLOTS)
                .map(|idx| {
                    let payload = make_salted_bytes(slot_salt(idx) ^ 0x11E6_0398, 4_096);
                    let (expected, expected_out) = reference_sfi_mem_streaming(&payload);
                    let tail_expect: [u8; 16] = expected_out[4080..4096].try_into().unwrap();
                    (payload, expected, tail_expect)
                })
                .collect();

            match engine {
                EngineKind::VerifiedJit | EngineKind::VerifiedInterp => {
                    let mode = if engine == EngineKind::VerifiedJit {
                        ExecMode::VerifiedJit
                    } else {
                        ExecMode::Interpreter
                    };
                    let mut prep = PreparedVerifiedModule::prepare(&wasm, mode);
                    prep.calibrate_slots("sfi_mem_streaming", |idx| {
                        let (ref payload, _, _) = slots[idx];
                        (
                            Some((0, payload.as_slice())),
                            vec![Value::I32(0), Value::I32(4096), Value::I32(4096)],
                        )
                    });
                    let proved = prep.is_proved_core();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref payload, expected, ref tail_expect) = slots[slot_idx];
                        let (v, tail) = prep.call_slot_with_mem_and_read(
                            slot_idx,
                            Some((0, payload)),
                            "sfi_mem_streaming",
                            &[
                                Value::I32(black_box(0)),
                                Value::I32(black_box(4096)),
                                Value::I32(black_box(4096)),
                            ],
                            Some((4096 + 4080, 16)),
                        );
                        assert_eq!(v, Value::I32(expected));
                        assert_eq!(tail.unwrap().as_slice(), tail_expect);
                        expected as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: proved,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::Wasmi => {
                    let w_eng = build_wasmi_bench_engine();
                    let w_mod = wasmi::Module::new(&w_eng, &wasm).unwrap();
                    let mut store = wasmi::Store::new(&w_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmi::Linker::<()>::new(&w_eng)
                        .instantiate(&mut store, &w_mod)
                        .unwrap()
                        .start(&mut store)
                        .unwrap();
                    let mem = inst.get_memory(&store, "memory").unwrap();
                    let func = inst
                        .get_typed_func::<(i32, i32, i32), i32>(&store, "sfi_mem_streaming")
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref payload, expected, ref tail_expect) = slots[slot_idx];
                        mem.write(&mut store, 0, payload).unwrap();
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func
                            .call(
                                &mut store,
                                (black_box(0), black_box(4096), black_box(4096)),
                            )
                            .unwrap();
                        assert_eq!(got, expected);
                        let mut tail = [0u8; 16];
                        mem.read(&store, 4096 + 4080, &mut tail).unwrap();
                        assert_eq!(&tail, tail_expect);
                        got as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::WasmtimeWinch | EngineKind::WasmtimeCranelift => {
                    let wt_eng = build_wasmtime_bench_engine(engine == EngineKind::WasmtimeWinch);
                    let wt_mod = wasmtime::Module::new(&wt_eng, &wasm).unwrap();
                    let mut store = wasmtime::Store::new(&wt_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmtime::Instance::new(&mut store, &wt_mod, &[]).unwrap();
                    let mem = inst.get_memory(&mut store, "memory").unwrap();
                    let func = inst
                        .get_typed_func::<(i32, i32, i32), i32>(&mut store, "sfi_mem_streaming")
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref payload, expected, ref tail_expect) = slots[slot_idx];
                        mem.write(&mut store, 0, payload).unwrap();
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func
                            .call(
                                &mut store,
                                (black_box(0), black_box(4096), black_box(4096)),
                            )
                            .unwrap();
                        assert_eq!(got, expected);
                        let mut tail = [0u8; 16];
                        mem.read(&store, 4096 + 4080, &mut tail).unwrap();
                        assert_eq!(&tail, tail_expect);
                        got as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
            }
        }

        "blake2s_rot_spill" => {
            let wat_src = build_wat_blake2s_rot_spill();
            let wasm = wat::parse_str(&wat_src).unwrap();
            let slots: Vec<(Vec<u8>, i32, [u8; 32])> = (0..=NUM_REP_SLOTS)
                .map(|idx| {
                    let payload = make_salted_bytes(slot_salt(idx) ^ 0x6A09_E667, 1_024);
                    let expected_digest = reference_blake2s_256(&payload);
                    let expected_word0 = i32::from_le_bytes([
                        expected_digest[0],
                        expected_digest[1],
                        expected_digest[2],
                        expected_digest[3],
                    ]);
                    (payload, expected_word0, expected_digest)
                })
                .collect();

            match engine {
                EngineKind::VerifiedJit | EngineKind::VerifiedInterp => {
                    let mode = if engine == EngineKind::VerifiedJit {
                        ExecMode::VerifiedJit
                    } else {
                        ExecMode::Interpreter
                    };
                    let mut prep = PreparedVerifiedModule::prepare(&wasm, mode);
                    prep.calibrate_slots("blake2s_256", |idx| {
                        let (ref payload, _, _) = slots[idx];
                        (
                            Some((256, payload.as_slice())),
                            vec![Value::I32(256), Value::I32(1024), Value::I32(128)],
                        )
                    });
                    let proved = prep.is_proved_core();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref payload, expected_word0, ref expected_digest) = slots[slot_idx];
                        let (v, out32) = prep.call_slot_with_mem_and_read(
                            slot_idx,
                            Some((256, payload)),
                            "blake2s_256",
                            &[
                                Value::I32(black_box(256)),
                                Value::I32(black_box(1024)),
                                Value::I32(black_box(128)),
                            ],
                            Some((128, 32)),
                        );
                        assert_eq!(v, Value::I32(expected_word0));
                        assert_eq!(out32.unwrap().as_slice(), expected_digest);
                        expected_word0 as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: proved,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::Wasmi => {
                    let w_eng = build_wasmi_bench_engine();
                    let w_mod = wasmi::Module::new(&w_eng, &wasm).unwrap();
                    let mut store = wasmi::Store::new(&w_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmi::Linker::<()>::new(&w_eng)
                        .instantiate(&mut store, &w_mod)
                        .unwrap()
                        .start(&mut store)
                        .unwrap();
                    let mem = inst.get_memory(&store, "memory").unwrap();
                    let func = inst
                        .get_typed_func::<(i32, i32, i32), i32>(&store, "blake2s_256")
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref payload, expected_word0, ref expected_digest) = slots[slot_idx];
                        mem.write(&mut store, 256, payload).unwrap();
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func
                            .call(
                                &mut store,
                                (black_box(256), black_box(1024), black_box(128)),
                            )
                            .unwrap();
                        assert_eq!(got, expected_word0);
                        let mut out32 = [0u8; 32];
                        mem.read(&store, 128, &mut out32).unwrap();
                        assert_eq!(&out32, expected_digest);
                        got as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::WasmtimeWinch | EngineKind::WasmtimeCranelift => {
                    let wt_eng = build_wasmtime_bench_engine(engine == EngineKind::WasmtimeWinch);
                    let wt_mod = wasmtime::Module::new(&wt_eng, &wasm).unwrap();
                    let mut store = wasmtime::Store::new(&wt_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmtime::Instance::new(&mut store, &wt_mod, &[]).unwrap();
                    let mem = inst.get_memory(&mut store, "memory").unwrap();
                    let func = inst
                        .get_typed_func::<(i32, i32, i32), i32>(&mut store, "blake2s_256")
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref payload, expected_word0, ref expected_digest) = slots[slot_idx];
                        mem.write(&mut store, 256, payload).unwrap();
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func
                            .call(
                                &mut store,
                                (black_box(256), black_box(1024), black_box(128)),
                            )
                            .unwrap();
                        assert_eq!(got, expected_word0);
                        let mut out32 = [0u8; 32];
                        mem.read(&store, 128, &mut out32).unwrap();
                        assert_eq!(&out32, expected_digest);
                        got as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
            }
        }

        "cfg_branch_sort" => {
            let sort_wasm = wat::parse_str(WAT_CFG_SHELLSORT).unwrap();
            let br_wasm = wat::parse_str(WAT_CFG_BR_TABLE).unwrap();
            let slots: Vec<(Vec<u8>, i32, i32, [u8; 16])> = (0..=NUM_REP_SLOTS)
                .map(|idx| {
                    let (vals, bytes) = make_salted_i32s(slot_salt(idx), 256);
                    let (exp_sort, exp_br, exp_sorted) = reference_cfg_branch_sort(&vals);
                    let mut exp_tail_bytes = [0u8; 16];
                    for k in 0..4 {
                        exp_tail_bytes[k * 4..(k + 1) * 4]
                            .copy_from_slice(&exp_sorted[252 + k].to_le_bytes());
                    }
                    (bytes, exp_sort, exp_br, exp_tail_bytes)
                })
                .collect();

            match engine {
                EngineKind::VerifiedJit | EngineKind::VerifiedInterp => {
                    let mode = if engine == EngineKind::VerifiedJit {
                        ExecMode::VerifiedJit
                    } else {
                        ExecMode::Interpreter
                    };
                    let mut prep_sort = PreparedVerifiedModule::prepare(&sort_wasm, mode);
                    prep_sort.calibrate_slots("cfg_shellsort", |idx| {
                        let (ref bytes, _, _, _) = slots[idx];
                        (
                            Some((0, bytes.as_slice())),
                            vec![Value::I32(0), Value::I32(256), Value::I32(2048)],
                        )
                    });
                    let mut prep_br = PreparedVerifiedModule::prepare(&br_wasm, mode);
                    prep_br.calibrate_slots("cfg_br_table", |idx| {
                        let (ref bytes, _, _, _) = slots[idx];
                        (Some((0, bytes.as_slice())), vec![Value::I32(0), Value::I32(256)])
                    });
                    let proved = prep_sort.is_proved_core() && prep_br.is_proved_core();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref bytes, exp_sort, exp_br, ref exp_tail_bytes) = slots[slot_idx];
                        let (v_sort, tail) = prep_sort.call_slot_with_mem_and_read(
                            slot_idx,
                            Some((0, bytes)),
                            "cfg_shellsort",
                            &[
                                Value::I32(black_box(0)),
                                Value::I32(black_box(256)),
                                Value::I32(black_box(2048)),
                            ],
                            Some((2048 + 252 * 4, 16)),
                        );
                        assert_eq!(v_sort, Value::I32(exp_sort));
                        assert_eq!(tail.unwrap().as_slice(), exp_tail_bytes);

                        let (v_br, _) = prep_br.call_slot_with_mem_and_read(
                            slot_idx,
                            Some((0, bytes)),
                            "cfg_br_table",
                            &[Value::I32(black_box(0)), Value::I32(black_box(256))],
                            None,
                        );
                        assert_eq!(v_br, Value::I32(exp_br));
                        (exp_sort ^ exp_br) as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: proved,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::Wasmi => {
                    let w_eng = build_wasmi_bench_engine();
                    let m_sort = wasmi::Module::new(&w_eng, &sort_wasm).unwrap();
                    let m_br = wasmi::Module::new(&w_eng, &br_wasm).unwrap();
                    let mut store = wasmi::Store::new(&w_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let linker = wasmi::Linker::<()>::new(&w_eng);
                    let i_sort = linker
                        .instantiate(&mut store, &m_sort)
                        .unwrap()
                        .start(&mut store)
                        .unwrap();
                    let i_br = linker
                        .instantiate(&mut store, &m_br)
                        .unwrap()
                        .start(&mut store)
                        .unwrap();
                    let mem_sort = i_sort.get_memory(&store, "memory").unwrap();
                    let mem_br = i_br.get_memory(&store, "memory").unwrap();
                    let f_sort = i_sort
                        .get_typed_func::<(i32, i32, i32), i32>(&store, "cfg_shellsort")
                        .unwrap();
                    let f_br = i_br
                        .get_typed_func::<(i32, i32), i32>(&store, "cfg_br_table")
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref bytes, exp_sort, exp_br, ref exp_tail_bytes) = slots[slot_idx];
                        mem_sort.write(&mut store, 0, bytes).unwrap();
                        mem_br.write(&mut store, 0, bytes).unwrap();
                        store.set_fuel(CALL_FUEL).unwrap();
                        let gs = f_sort
                            .call(
                                &mut store,
                                (black_box(0), black_box(256), black_box(2048)),
                            )
                            .unwrap();
                        assert_eq!(gs, exp_sort);
                        let mut tail = [0u8; 16];
                        mem_sort.read(&store, 2048 + 252 * 4, &mut tail).unwrap();
                        assert_eq!(&tail, exp_tail_bytes);
                        let gb = f_br
                            .call(&mut store, (black_box(0), black_box(256)))
                            .unwrap();
                        assert_eq!(gb, exp_br);
                        (gs ^ gb) as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::WasmtimeWinch | EngineKind::WasmtimeCranelift => {
                    let wt_eng = build_wasmtime_bench_engine(engine == EngineKind::WasmtimeWinch);
                    let m_sort = wasmtime::Module::new(&wt_eng, &sort_wasm).unwrap();
                    let m_br = wasmtime::Module::new(&wt_eng, &br_wasm).unwrap();
                    let mut store = wasmtime::Store::new(&wt_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let i_sort = wasmtime::Instance::new(&mut store, &m_sort, &[]).unwrap();
                    let i_br = wasmtime::Instance::new(&mut store, &m_br, &[]).unwrap();
                    let mem_sort = i_sort.get_memory(&mut store, "memory").unwrap();
                    let mem_br = i_br.get_memory(&mut store, "memory").unwrap();
                    let f_sort = i_sort
                        .get_typed_func::<(i32, i32, i32), i32>(&mut store, "cfg_shellsort")
                        .unwrap();
                    let f_br = i_br
                        .get_typed_func::<(i32, i32), i32>(&mut store, "cfg_br_table")
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref bytes, exp_sort, exp_br, ref exp_tail_bytes) = slots[slot_idx];
                        mem_sort.write(&mut store, 0, bytes).unwrap();
                        mem_br.write(&mut store, 0, bytes).unwrap();
                        store.set_fuel(CALL_FUEL).unwrap();
                        let gs = f_sort
                            .call(
                                &mut store,
                                (black_box(0), black_box(256), black_box(2048)),
                            )
                            .unwrap();
                        assert_eq!(gs, exp_sort);
                        let mut tail = [0u8; 16];
                        mem_sort.read(&store, 2048 + 252 * 4, &mut tail).unwrap();
                        assert_eq!(&tail, exp_tail_bytes);
                        let gb = f_br
                            .call(&mut store, (black_box(0), black_box(256)))
                            .unwrap();
                        assert_eq!(gb, exp_br);
                        (gs ^ gb) as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
            }
        }

        "ieee754_float_kernel" => {
            let wasm = wat::parse_str(WAT_IEEE754_FLOAT_KERNEL).unwrap();
            let slots: Vec<(Vec<u8>, i64, [u8; 8])> = (0..=NUM_REP_SLOTS)
                .map(|idx| {
                    let (fvals, bytes) = make_salted_f64s(slot_salt(idx), 128);
                    let (expected_bits, exp_vec) = reference_ieee754_float_kernel(&fvals);
                    (bytes, expected_bits, exp_vec[127].to_le_bytes())
                })
                .collect();

            match engine {
                EngineKind::VerifiedJit | EngineKind::VerifiedInterp => {
                    let mode = if engine == EngineKind::VerifiedJit {
                        ExecMode::VerifiedJit
                    } else {
                        ExecMode::Interpreter
                    };
                    let mut prep = PreparedVerifiedModule::prepare(&wasm, mode);
                    prep.calibrate_slots("ieee754_float_kernel", |idx| {
                        let (ref bytes, _, _) = slots[idx];
                        (
                            Some((0, bytes.as_slice())),
                            vec![
                                Value::I32(0),
                                Value::I32(128),
                                Value::I32(1024),
                                Value::F64Bits(0.0f64.to_bits()),
                            ],
                        )
                    });
                    let proved = prep.is_proved_core();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref bytes, expected_bits, ref last_f64_bytes) = slots[slot_idx];
                        let (v, last8) = prep.call_slot_with_mem_and_read(
                            slot_idx,
                            Some((0, bytes)),
                            "ieee754_float_kernel",
                            &[
                                Value::I32(black_box(0)),
                                Value::I32(black_box(128)),
                                Value::I32(black_box(1024)),
                                Value::F64Bits(black_box(0.0f64.to_bits())),
                            ],
                            Some((1024 + 127 * 8, 8)),
                        );
                        assert_eq!(v, Value::I64(expected_bits));
                        assert_eq!(last8.unwrap().as_slice(), last_f64_bytes);
                        expected_bits as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: proved,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::Wasmi => {
                    let w_eng = build_wasmi_bench_engine();
                    let w_mod = wasmi::Module::new(&w_eng, &wasm).unwrap();
                    let mut store = wasmi::Store::new(&w_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmi::Linker::<()>::new(&w_eng)
                        .instantiate(&mut store, &w_mod)
                        .unwrap()
                        .start(&mut store)
                        .unwrap();
                    let mem = inst.get_memory(&store, "memory").unwrap();
                    let func = inst
                        .get_typed_func::<(i32, i32, i32, wasmi::core::F64), i64>(
                            &store,
                            "ieee754_float_kernel",
                        )
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref bytes, expected_bits, ref last_f64_bytes) = slots[slot_idx];
                        mem.write(&mut store, 0, bytes).unwrap();
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func
                            .call(
                                &mut store,
                                (
                                    black_box(0),
                                    black_box(128),
                                    black_box(1024),
                                    wasmi::core::F64::from_float(black_box(0.0f64)),
                                ),
                            )
                            .unwrap();
                        assert_eq!(got, expected_bits);
                        let mut last8 = [0u8; 8];
                        mem.read(&store, 1024 + 127 * 8, &mut last8).unwrap();
                        assert_eq!(&last8, last_f64_bytes);
                        got as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::WasmtimeWinch | EngineKind::WasmtimeCranelift => {
                    let wt_eng = build_wasmtime_bench_engine(engine == EngineKind::WasmtimeWinch);
                    let wt_mod = wasmtime::Module::new(&wt_eng, &wasm).unwrap();
                    let mut store = wasmtime::Store::new(&wt_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmtime::Instance::new(&mut store, &wt_mod, &[]).unwrap();
                    let mem = inst.get_memory(&mut store, "memory").unwrap();
                    let func = inst
                        .get_typed_func::<(i32, i32, i32, f64), i64>(
                            &mut store,
                            "ieee754_float_kernel",
                        )
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref bytes, expected_bits, ref last_f64_bytes) = slots[slot_idx];
                        mem.write(&mut store, 0, bytes).unwrap();
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func
                            .call(
                                &mut store,
                                (
                                    black_box(0),
                                    black_box(128),
                                    black_box(1024),
                                    black_box(0.0f64),
                                ),
                            )
                            .unwrap();
                        assert_eq!(got, expected_bits);
                        let mut last8 = [0u8; 8];
                        mem.read(&store, 1024 + 127 * 8, &mut last8).unwrap();
                        assert_eq!(&last8, last_f64_bytes);
                        got as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
            }
        }

        "simd_v128_kernel" => {
            let simd_wasm = wat::parse_str(WAT_SIMD_V128_KERNEL).unwrap();
            let slots: Vec<(Vec<u8>, i32, [u8; 16])> = (0..=NUM_REP_SLOTS)
                .map(|idx| {
                    let payload = make_salted_bytes(slot_salt(idx) ^ 0xFD00_0128, 2_048);
                    let (expected, expected_last16) = reference_simd_v128_kernel(&payload);
                    (payload, expected, expected_last16)
                })
                .collect();

            match engine {
                EngineKind::VerifiedJit | EngineKind::VerifiedInterp => {
                    let mode = if engine == EngineKind::VerifiedJit {
                        ExecMode::VerifiedJit
                    } else {
                        ExecMode::Interpreter
                    };
                    let mut prep = PreparedVerifiedModule::prepare(&simd_wasm, mode);
                    prep.calibrate_slots("simd_v128_kernel", |idx| {
                        let (ref payload, _, _) = slots[idx];
                        (
                            Some((0, payload.as_slice())),
                            vec![Value::I32(0), Value::I32(2048), Value::I32(2048)],
                        )
                    });
                    let proved = prep.is_proved_core();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref payload, expected, ref expected_last16) = slots[slot_idx];
                        let (v, last16) = prep.call_slot_with_mem_and_read(
                            slot_idx,
                            Some((0, payload)),
                            "simd_v128_kernel",
                            &[
                                Value::I32(black_box(0)),
                                Value::I32(black_box(2048)),
                                Value::I32(black_box(2048)),
                            ],
                            Some((2048 + 2032, 16)),
                        );
                        assert_eq!(v, Value::I32(expected));
                        assert_eq!(last16.unwrap().as_slice(), expected_last16);
                        expected as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: proved,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::Wasmi => {
                    let w_eng = build_wasmi_bench_engine();
                    let w_mod = wasmi::Module::new(&w_eng, &simd_wasm).unwrap();
                    let mut store = wasmi::Store::new(&w_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmi::Linker::<()>::new(&w_eng)
                        .instantiate(&mut store, &w_mod)
                        .unwrap()
                        .start(&mut store)
                        .unwrap();
                    let mem = inst.get_memory(&store, "memory").unwrap();
                    let func = inst
                        .get_typed_func::<(i32, i32, i32), i32>(&store, "simd_v128_kernel")
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref payload, expected, ref expected_last16) = slots[slot_idx];
                        mem.write(&mut store, 0, payload).unwrap();
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func
                            .call(
                                &mut store,
                                (black_box(0), black_box(2048), black_box(2048)),
                            )
                            .unwrap();
                        assert_eq!(got, expected);
                        let mut last16 = [0u8; 16];
                        mem.read(&store, 2048 + 2032, &mut last16).unwrap();
                        assert_eq!(&last16, expected_last16);
                        got as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::WasmtimeWinch | EngineKind::WasmtimeCranelift => {
                    let is_winch = engine == EngineKind::WasmtimeWinch;
                    let wt_eng = build_wasmtime_bench_engine(is_winch);
                    let mut used_winch_fallback = false;
                    let wt_mod = match wasmtime::Module::new(&wt_eng, &simd_wasm) {
                        Ok(m) => m,
                        Err(_) if is_winch => {
                            used_winch_fallback = true;
                            let scalar_wasm = wat::parse_str(
                                verified_wasm::workloads::WAT_SIMD_V128_WINCH_SCALAR_LANES,
                            )
                            .unwrap();
                            wasmtime::Module::new(&wt_eng, &scalar_wasm)
                                .expect("Winch 29 scalar-lane SIMD fallback compile")
                        }
                        Err(e) => panic!("wasmtime SIMD compile failed: {e}"),
                    };
                    let mut store = wasmtime::Store::new(&wt_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmtime::Instance::new(&mut store, &wt_mod, &[]).unwrap();
                    let mem = inst.get_memory(&mut store, "memory").unwrap();
                    let func = inst
                        .get_typed_func::<(i32, i32, i32), i32>(&mut store, "simd_v128_kernel")
                        .unwrap();
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref payload, expected, ref expected_last16) = slots[slot_idx];
                        mem.write(&mut store, 0, payload).unwrap();
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func
                            .call(
                                &mut store,
                                (black_box(0), black_box(2048), black_box(2048)),
                            )
                            .unwrap();
                        assert_eq!(got, expected);
                        let mut last16 = [0u8; 16];
                        mem.read(&store, 2048 + 2032, &mut last16).unwrap();
                        assert_eq!(&last16, expected_last16);
                        got as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: used_winch_fallback,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
            }
        }

        "decode_validate_compile" => {
            let slots: Vec<(Vec<u8>, i32, i32)> = (0..=NUM_REP_SLOTS)
                .map(|idx| {
                    let bundle = build_salted_compile_bundle(slot_salt(idx));
                    assert!(
                        (20_480..=34_816).contains(&bundle.0.len()),
                        "expected ~20-32 KiB compile bundle, got {} bytes",
                        bundle.0.len()
                    );
                    bundle
                })
                .collect();

            match engine {
                EngineKind::VerifiedJit | EngineKind::VerifiedInterp => {
                    let mode = if engine == EngineKind::VerifiedJit {
                        ExecMode::VerifiedJit
                    } else {
                        ExecMode::Interpreter
                    };
                    let eng = Engine::new(Config {
                        exec_mode: mode,
                        ..Config::rattle_seed_core_no_wasmi()
                    })
                    .unwrap();
                    let expected_slot_fuels: Vec<u64> = slots
                        .iter()
                        .map(|(wasm_bundle, arg, expected)| {
                            let m_cal = Module::validate(&eng, wasm_bundle).unwrap();
                            assert!(m_cal.is_proved_core());
                            let mut inst_cal = Instance::instantiate(&m_cal).unwrap();
                            let irec = inst_cal
                                .call_metered_with_mode(
                                    "entry",
                                    &[Value::I32(*arg)],
                                    CALL_FUEL,
                                    ExecMode::Interpreter,
                                )
                                .unwrap();
                            assert!(irec.executed_by_proved_core && irec.trap.is_none());
                            assert_eq!(irec.value, Some(Value::I32(*expected)));
                            assert!(irec.fuel_consumed > 0);
                            irec.fuel_consumed
                        })
                        .collect();
                    if mode == ExecMode::VerifiedJit {
                        let (ref b_wasm, b_arg, _) = slots[NUM_REP_SLOTS];
                        let b_fuel = expected_slot_fuels[NUM_REP_SLOTS];
                        let m_b = Module::validate(&eng, b_wasm).unwrap();
                        let mut inst_b = Instance::instantiate(&m_b).unwrap();
                        let brec = inst_b
                            .call_metered_with_mode(
                                "entry",
                                &[Value::I32(b_arg)],
                                b_fuel - 1,
                                ExecMode::VerifiedJit,
                            )
                            .unwrap();
                        assert!(brec.executed_by_proved_core);
                        assert_eq!(
                            brec.trap,
                            Some(Trap::OutOfFuel),
                            "Pre-loop JIT fuel-boundary check failed on decode_validate_compile: {brec:?}"
                        );
                    }
                    type LastCompiledSlot = Option<(Instance, i32, i32, u64)>;
                    let last_compiled: std::rc::Rc<std::cell::RefCell<LastCompiledSlot>> =
                        std::rc::Rc::new(std::cell::RefCell::new(None));
                    let last_compiled_post = std::rc::Rc::clone(&last_compiled);

                    let step = move |slot_idx: usize| -> u64 {
                        let (ref wasm_bundle, arg, expected) = slots[slot_idx];
                        let exp_fuel = expected_slot_fuels[slot_idx];
                        let m = Module::validate(&eng, black_box(wasm_bundle)).unwrap();
                        assert!(m.is_proved_core());
                        let mut inst = Instance::instantiate(&m).unwrap();
                        if mode == ExecMode::VerifiedJit {
                            assert!(inst.jit_machine_code().unwrap().len() > 8_192);
                        }
                        let rec = inst
                            .call_metered_with_mode(
                                "entry",
                                &[Value::I32(black_box(arg))],
                                CALL_FUEL,
                                mode,
                            )
                            .unwrap();
                        assert!(rec.executed_by_proved_core);
                        assert_eq!(rec.value, Some(Value::I32(expected)));
                        assert_eq!(rec.fuel_consumed, exp_fuel);
                        *last_compiled.borrow_mut() = Some((inst, arg, expected, exp_fuel));
                        expected as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    let post = Box::new(move || {
                        let (mut inst, arg, expected, exp_fuel) = last_compiled_post
                            .borrow_mut()
                            .take()
                            .expect("compiled instance must exist after loop");
                        let rec = inst
                            .call_metered_with_mode(
                                "entry",
                                &[Value::I32(black_box(arg))],
                                CALL_FUEL,
                                mode,
                            )
                            .unwrap();
                        assert!(rec.executed_by_proved_core);
                        assert_eq!(rec.value, Some(Value::I32(expected)));
                        assert_eq!(rec.fuel_consumed, exp_fuel);
                    });
                    PreparedWorkload {
                        proved_core: true,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: Some(post),
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::Wasmi => {
                    let w_eng = build_wasmi_bench_engine();
                    let linker = wasmi::Linker::<()>::new(&w_eng);
                    let step = move |slot_idx: usize| -> u64 {
                        let (ref wasm_bundle, arg, expected) = slots[slot_idx];
                        let w_mod = wasmi::Module::new(&w_eng, black_box(wasm_bundle)).unwrap();
                        let mut store = wasmi::Store::new(&w_eng, ());
                        store.set_fuel(CALL_FUEL).unwrap();
                        let inst = linker
                            .instantiate(&mut store, &w_mod)
                            .unwrap()
                            .start(&mut store)
                            .unwrap();
                        let func = inst.get_typed_func::<i32, i32>(&store, "entry").unwrap();
                        let got = func.call(&mut store, black_box(arg)).unwrap();
                        assert_eq!(got, expected);
                        got as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::WasmtimeWinch | EngineKind::WasmtimeCranelift => {
                    let wt_eng = build_wasmtime_bench_engine(engine == EngineKind::WasmtimeWinch);
                    let step = move |slot_idx: usize| -> u64 {
                        let (ref wasm_bundle, arg, expected) = slots[slot_idx];
                        let wt_mod =
                            wasmtime::Module::new(&wt_eng, black_box(wasm_bundle)).unwrap();
                        let mut store = wasmtime::Store::new(&wt_eng, ());
                        store.set_fuel(CALL_FUEL).unwrap();
                        let inst = wasmtime::Instance::new(&mut store, &wt_mod, &[]).unwrap();
                        let func = inst
                            .get_typed_func::<i32, i32>(&mut store, "entry")
                            .unwrap();
                        let got = func.call(&mut store, black_box(arg)).unwrap();
                        assert_eq!(got, expected);
                        got as u32 as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
            }
        }

        "adversarial_wasm_torture" => {
            let wasm = wat::parse_str(build_wat_adversarial_wasm_torture()).unwrap();
            let slots: Vec<(Vec<u8>, i64, Vec<u8>)> = (0..=NUM_REP_SLOTS)
                .map(|idx| {
                    let payload = make_salted_bytes(slot_salt(idx) ^ 0xD1B5_4A32_D192_ED03, 512);
                    let (exp_digest, exp_mem) = reference_adversarial_wasm_torture(&payload);
                    (payload, exp_digest, exp_mem)
                })
                .collect();

            match engine {
                EngineKind::VerifiedJit | EngineKind::VerifiedInterp => {
                    let mode = if engine == EngineKind::VerifiedJit {
                        ExecMode::VerifiedJit
                    } else {
                        ExecMode::Interpreter
                    };
                    let mut prep = PreparedVerifiedModule::prepare(&wasm, mode);
                    prep.calibrate_slots("adversarial_wasm_torture", |idx| {
                        let (ref payload, _, _) = slots[idx];
                        (
                            Some((0, payload.as_slice())),
                            vec![Value::I32(0), Value::I32(512), Value::I32(1024)],
                        )
                    });
                    let proved = prep.is_proved_core();
                    assert!(
                        proved,
                        "adversarial_wasm_torture must execute 100% inside ProvedCore"
                    );
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref payload, exp_digest, ref exp_mem) = slots[slot_idx];
                        let (v, mem_opt) = prep.call_slot_with_mem_and_read(
                            slot_idx,
                            Some((0, black_box(payload.as_slice()))),
                            "adversarial_wasm_torture",
                            &[
                                Value::I32(black_box(0)),
                                Value::I32(black_box(512)),
                                Value::I32(black_box(1024)),
                            ],
                            Some((1024, 512)),
                        );
                        assert_eq!(v, Value::I64(exp_digest));
                        assert_eq!(mem_opt.as_deref(), Some(exp_mem.as_slice()));
                        exp_digest as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: proved,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::Wasmi => {
                    let w_eng = build_wasmi_bench_engine();
                    let w_mod = wasmi::Module::new(&w_eng, &wasm).unwrap();
                    let mut store = wasmi::Store::new(&w_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmi::Linker::<()>::new(&w_eng)
                        .instantiate(&mut store, &w_mod)
                        .unwrap()
                        .start(&mut store)
                        .unwrap();
                    let mem = inst.get_memory(&store, "memory").unwrap();
                    let func = inst
                        .get_typed_func::<(i32, i32, i32), i64>(&store, "adversarial_wasm_torture")
                        .unwrap();
                    let mut out_buf = vec![0u8; 512];
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref payload, exp_digest, ref exp_mem) = slots[slot_idx];
                        mem.write(&mut store, 0, black_box(payload.as_slice())).unwrap();
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func
                            .call(
                                &mut store,
                                (black_box(0), black_box(512), black_box(1024)),
                            )
                            .unwrap();
                        assert_eq!(got, exp_digest);
                        mem.read(&store, 1024, &mut out_buf).unwrap();
                        assert_eq!(&out_buf, exp_mem);
                        got as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
                #[cfg(feature = "bench-engines")]
                EngineKind::WasmtimeWinch | EngineKind::WasmtimeCranelift => {
                    let wt_eng = build_wasmtime_bench_engine(engine == EngineKind::WasmtimeWinch);
                    let wt_mod = wasmtime::Module::new(&wt_eng, &wasm).unwrap();
                    let mut store = wasmtime::Store::new(&wt_eng, ());
                    store.set_fuel(CALL_FUEL).unwrap();
                    let inst = wasmtime::Instance::new(&mut store, &wt_mod, &[]).unwrap();
                    let mem = inst.get_memory(&mut store, "memory").unwrap();
                    let func = inst
                        .get_typed_func::<(i32, i32, i32), i64>(&mut store, "adversarial_wasm_torture")
                        .unwrap();
                    let mut out_buf = vec![0u8; 512];
                    let mut step = move |slot_idx: usize| -> u64 {
                        let (ref payload, exp_digest, ref exp_mem) = slots[slot_idx];
                        mem.write(&mut store, 0, black_box(payload.as_slice())).unwrap();
                        store.set_fuel(CALL_FUEL).unwrap();
                        let got = func
                            .call(
                                &mut store,
                                (black_box(0), black_box(512), black_box(1024)),
                            )
                            .unwrap();
                        assert_eq!(got, exp_digest);
                        mem.read(&store, 1024, &mut out_buf).unwrap();
                        assert_eq!(&out_buf, exp_mem);
                        got as u64
                    };
                    let _ = step(NUM_REP_SLOTS);
                    PreparedWorkload {
                        proved_core: false,
                        winch_scalar_simd_fallback: false,
                        runner: Box::new(move |rep| step(rep % NUM_REP_SLOTS)),
                        post_check: None,
                    }
                }
            }
        }

        other => panic!("Unknown --workload `{other}`"),
    }
}

pub fn workload_work_units(slug: &str) -> u64 {
    match slug {
        "int_alu_loops" => 32,
        "call_frames_recursion" => 250,
        "sfi_mem_streaming" => 55,
        "blake2s_rot_spill" => 24,
        "cfg_branch_sort" => 44,
        "ieee754_float_kernel" => 26,
        "simd_v128_kernel" => 24,
        "decode_validate_compile" => 2_600,
        "adversarial_wasm_torture" => 24,
        _ => 1,
    }
}

fn measure_once_and_k<F: FnMut(usize) -> u64>(
    pmu: Option<&UserInsnCounter>,
    mut f: F,
) -> (Option<u64>, u64) {
    let _ = f(0);
    let insns = pmu.and_then(|c| {
        let c1 = c.measure(|| {
            let _ = f(0);
        })?;
        let c5 = c.measure(|| {
            for rep in 0..5 {
                let _ = f(rep);
            }
        })?;
        Some(c5.saturating_sub(c1) / 4)
    });
    let mut samples = Vec::with_capacity(7);
    for _ in 0..7 {
        let t0 = rdtsc_cycles();
        let _ = f(0);
        let d1 = rdtsc_cycles().saturating_sub(t0);
        let t1 = rdtsc_cycles();
        for rep in 0..5 {
            let _ = f(rep);
        }
        let d5 = rdtsc_cycles().saturating_sub(t1);
        samples.push(d5.saturating_sub(d1) / 4);
    }
    (insns, median_u64(samples))
}

fn main() {
    assert_eq!(
        u32::from_le_bytes(reference_blake2s_256(b"")[..4].try_into().unwrap()),
        0x307A_2169
    );
    assert_eq!(
        u32::from_le_bytes(reference_blake2s_256(b"abc")[..4].try_into().unwrap()),
        0x8C5E_8C50
    );

    let mut salt: u64 = 0x2026_1219_5741_534D;
    let mut workload_arg: Option<String> = None;
    let mut reps_arg: Option<usize> = None;
    let mut engine = EngineKind::VerifiedJit;
    let mut cachegrind_fast = false;

    let args: Vec<String> = env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--salt" => {
                i += 1;
                assert!(i < args.len(), "--salt requires a value");
                salt = parse_salt_u64(&args[i]);
            }
            "--workload" => {
                i += 1;
                assert!(i < args.len(), "--workload requires a value");
                workload_arg = Some(args[i].clone());
            }
            "--reps" => {
                i += 1;
                assert!(i < args.len(), "--reps requires an integer K >= 1");
                let k: usize = args[i].parse().expect("--reps must be an integer");
                assert!((1..=1000).contains(&k), "--reps K must be in 1..=1000");
                reps_arg = Some(k);
            }
            "--engine" => {
                i += 1;
                assert!(i < args.len(), "--engine requires a value");
                engine = EngineKind::parse(&args[i]);
            }
            "--cachegrind-fast" => {
                cachegrind_fast = true;
            }
            _ => {}
        }
        i += 1;
    }

    if workload_arg.as_deref() == Some("withheld") {
        let verified = verify_32_salted_withheld_modules(salt);
        let rec = SingleWorkloadReceipt {
            workload: "withheld".into(),
            engine: engine.as_str(),
            reps: reps_arg.unwrap_or(1),
            proved_core: true,
            winch_scalar_simd_fallback: false,
            digest: format!("0x{salt:016x}"),
            salted_withheld_verified: verified,
        };
        println!("{}", serde_json::to_string(&rec).unwrap());
        return;
    }

    if let Some(ref slug) = workload_arg {
        if slug != "all" {
            let reps = reps_arg.unwrap_or(5);
            let mut prep = prepare_workload_runner(slug, engine, salt);
            let mut folded: u64 = 0xCBF2_9CE4_8422_2325;
            for rep in 0..reps {
                let out = (prep.runner)(rep);
                folded = (folded ^ out).rotate_left(13).wrapping_mul(0x0100_0000_01B3);
            }
            if let Some(post) = prep.post_check.take() {
                post();
            }
            let rec = SingleWorkloadReceipt {
                workload: slug.clone(),
                engine: engine.as_str(),
                reps,
                proved_core: prep.proved_core,
                winch_scalar_simd_fallback: prep.winch_scalar_simd_fallback,
                digest: format!("0x{folded:016x}"),
                salted_withheld_verified: 0,
            };
            println!("{}", serde_json::to_string(&rec).unwrap());
            return;
        }
    }

    if cachegrind_fast || reps_arg.is_some() {
        let reps = reps_arg.unwrap_or(5);
        let withheld_cnt =
            if engine == EngineKind::VerifiedJit || engine == EngineKind::VerifiedInterp {
                verify_32_salted_withheld_modules(salt)
            } else {
                0
            };
        let mut preps: Vec<PreparedWorkload> = WORKLOAD_SLUGS
            .iter()
            .map(|&slug| prepare_workload_runner(slug, engine, salt))
            .collect();
        let mut folded: u64 = 0xCBF2_9CE4_8422_2325;
        for rep in 0..reps {
            for p in &mut preps {
                let out = (p.runner)(rep);
                folded = (folded ^ out).rotate_left(13).wrapping_mul(0x0100_0000_01B3);
            }
        }
        for p in &mut preps {
            if let Some(post) = p.post_check.take() {
                post();
            }
        }
        let rec = SingleWorkloadReceipt {
            workload: "all".into(),
            engine: engine.as_str(),
            reps,
            proved_core: engine == EngineKind::VerifiedJit || engine == EngineKind::VerifiedInterp,
            winch_scalar_simd_fallback: preps.iter().any(|p| p.winch_scalar_simd_fallback),
            digest: format!("0x{folded:016x}"),
            salted_withheld_verified: withheld_cnt,
        };
        println!("{}", serde_json::to_string(&rec).unwrap());
        return;
    }

    let _ = pin_current_thread_to_core(2);
    let pmu = UserInsnCounter::try_open();
    let withheld_cnt = verify_32_salted_withheld_modules(salt);

    let mut per_wl = BTreeMap::new();
    let mut scores = Vec::with_capacity(WORKLOAD_SLUGS.len());
    let mut total_jit_insns: u64 = 0;
    let mut all_insns_present = true;
    let mut total_jit_cycles: u64 = 0;

    for &slug in &WORKLOAD_SLUGS {
        let mut prep = prepare_workload_runner(slug, EngineKind::VerifiedJit, salt);
        let (insns_opt, med_cyc) = measure_once_and_k(pmu.as_ref(), &mut prep.runner);
        if let Some(post) = prep.post_check.take() {
            post();
        }
        let raw_metric = insns_opt.unwrap_or(med_cyc);
        if let Some(iv) = insns_opt {
            total_jit_insns = total_jit_insns.saturating_add(iv);
        } else {
            all_insns_present = false;
        }
        total_jit_cycles = total_jit_cycles.saturating_add(med_cyc);
        let wu = workload_work_units(slug);
        let norm = (raw_metric / wu).max(1);
        scores.push((slug.to_string(), norm));
        per_wl.insert(
            slug.to_string(),
            PmuWorkloadTelemetry {
                retired_insns: insns_opt,
                median_cycles: med_cyc,
                work_units: wu,
                normalized_score: norm,
                proved_core: prep.proved_core,
            },
        );
    }

    let mean_9 = scores.iter().map(|(_, s)| *s).sum::<u64>() / (scores.len() as u64);
    let (worst_workload, worst_9) = scores
        .iter()
        .max_by_key(|(_, s)| *s)
        .map(|(k, v)| (k.clone(), *v))
        .unwrap();
    let universal_score = (mean_9 + worst_9) / 2;

    let rep = RatchetRunReport {
        public_workloads_verified: WORKLOAD_SLUGS.len(),
        salted_withheld_verified: withheld_cnt,
        pmu_available: pmu.is_some(),
        universal_score,
        mean_9,
        worst_9,
        worst_workload,
        workloads: per_wl,
        jit_retired_insns: if all_insns_present {
            Some(total_jit_insns)
        } else {
            None
        },
        jit_median_cycles: total_jit_cycles,
        interp_retired_insns: None,
        interp_median_cycles: 0,
    };
    println!("{}", serde_json::to_string(&rep).unwrap());
}
