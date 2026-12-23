//! Head-to-Head Hardware PMU + Deterministic Cachegrind Stage-2 Universal Benchmark Suite (`bench_compare`).
//!
//! Empirically measures all 5 WebAssembly engines:
//!   1. `VerifiedWasm Stage 2 (Rattle Core-2.0 Interpreter, 154/270 proved)`
//!   2. `VerifiedWasm Stage 3 (Rattle Core-2.0 x86-64-v3 JIT, 154/270 proved)`
//!   3. `wasmi 0.45 (Unverified Rust Interpreter)`
//!   4. `Wasmtime 29 Winch (Unverified Baseline JIT)`
//!   5. `Wasmtime 29 Cranelift (Unverified Opt JIT)`
//!
//! across all 8 orthogonal W3C WebAssembly workloads under BOTH:
//!   - Pinned-core hardware PMU (`instructions:u` + `rdtscp` median cycles via `(K=5 - K=1) / 4`), and
//!   - Deterministic Valgrind Cachegrind 13-counter virtual cycles (`ir + 5*l1_misses + 50*ll_misses + 10*branch_mispreds`)
//!     using the Universal `(mean_9 + worst_9) // 2` scoreboard (`wasm-core20-x86-64-universal-9w-v2`).

use serde::Serialize;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use verified_wasm::perf_counter::{
    UserInsnCounter, median_u64, pin_current_thread_to_core, rdtsc_cycles,
};
use verified_wasm::workloads::{
    WAT_BLAKE2S, WAT_CALL_FRAMES_RECURSION, WAT_CFG_BR_TABLE, WAT_CFG_SHELLSORT,
    WAT_IEEE754_FLOAT_KERNEL, WAT_INT_ALU_LOOPS, WAT_SFI_MEM_STREAMING, WAT_SIMD_V128_KERNEL,
    WAT_SIMD_V128_WINCH_SCALAR_LANES, WORKLOAD_SLUGS, build_salted_compile_bundle, build_wat_adversarial_wasm_torture, reference_adversarial_wasm_torture,
    build_wat_blake2s_rot_spill, reference_call_frames_recursion, reference_cfg_branch_sort,
    reference_ieee754_float_kernel, reference_int_alu_loops, reference_sfi_mem_streaming,
    reference_simd_v128_kernel, rep_salt, splitmix64,
};
use verified_wasm::{Config, Engine, Error, ExecMode, Instance, Module, Value};

const BENCH_SALT: u64 = 0x2026_1219_5741_534D;
const BENCH_SALT_HEX: &str = "0x202612195741534D";
const CALL_FUEL: u64 = 10_000_000;
const MIN_STEP_DELTA: u64 = 250;
const MAX_WORKLOAD_REGRESSION_BPS: u64 = 2_000;
const NUM_REP_SLOTS: usize = 8;

#[derive(Serialize, Clone, Debug)]
struct WorkloadSpecDoc {
    slug: String,
    work_units: u64,
    subsystem: String,
    proved_day0: bool,
}

#[derive(Serialize, Clone, Debug)]
struct WorkloadResult {
    slug: String,
    workload: String,
    work_units: u64,
    proved_core_day0: bool,
    expected_result: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    verified_wasm_jit_cg_score: u64,
    verified_wasm_interp_cg_score: u64,
    wasmi_cg_score: u64,
    wasmtime_winch_cg_score: u64,
    wasmtime_cranelift_cg_score: u64,
    verified_wasm_interp_insns: Option<u64>,
    verified_wasm_interp_cycles: u64,
    verified_wasm_jit_insns: Option<u64>,
    verified_wasm_jit_cycles: u64,
    wasmi_insns: Option<u64>,
    wasmi_cycles: u64,
    wasmtime_winch_insns: Option<u64>,
    wasmtime_winch_cycles: u64,
    wasmtime_cranelift_insns: Option<u64>,
    wasmtime_cranelift_cycles: u64,
}

#[derive(Serialize, Clone, Debug)]
struct EngineSummary {
    engine: String,
    engine_id: String,
    universal_score: u64,
    mean_9: u64,
    worst_9: u64,
    worst_workload: String,
    validation_mb_per_s: f64,
    compile_latency_us: f64,
    binary_or_lib_kb: u64,
    verified_tcb_loc: Option<u64>,
}

#[derive(Serialize, Clone, Debug)]
struct CachegrindWorkloadScore {
    score: u64,
    vcycles_per_rep: u64,
    ir_per_rep: u64,
    l1_misses_per_rep: u64,
    ll_misses_per_rep: u64,
    branch_mispreds_per_rep: u64,
    k1_ir: u64,
    k1_vcycles: u64,
    work_units: u64,
    proved_core: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
struct CachegrindEngineScoreboard {
    universal_score: u64,
    mean_9: u64,
    worst_9: u64,
    worst_workload: String,
    bottleneck_queue: Vec<String>,
    workloads: BTreeMap<String, CachegrindWorkloadScore>,
}

#[derive(Serialize, Clone, Debug)]
struct StretchTargetsDoc {
    step_2pct_1x: u64,
    leap_6pct_2x: u64,
    architectural_15pct_4x: u64,
}

#[derive(Serialize, Clone, Debug)]
struct UniversalStage2Config {
    stage_id: String,
    metric: String,
    formula: String,
    virtual_cycles_formula: String,
    differential: String,
    canonical_salt: String,
    min_step_delta: u64,
    max_workload_regression_bps: u64,
    compile_bundle_wasm_bytes: usize,
    day0_universal_score: u64,
    day0_mean_9: u64,
    day0_worst_9: u64,
    day0_worst_workload: String,
    day0_bottleneck_queue: Vec<String>,
    stretch_targets: StretchTargetsDoc,
    boss_markers: BTreeMap<String, u64>,
    workload_specs: Vec<WorkloadSpecDoc>,
    engines: BTreeMap<String, CachegrindEngineScoreboard>,
}

#[derive(Serialize, Debug)]
struct BenchmarkReport {
    platform: String,
    pinned_core: bool,
    pmu_instructions_u_available: bool,
    universal_ratchet_stage2: UniversalStage2Config,
    engines: Vec<EngineSummary>,
    workloads: Vec<WorkloadResult>,
}

fn workload_meta(slug: &str) -> (u64, &'static str, &'static str, bool) {
    match slug {
        "int_alu_loops" => (
            32,
            "int_alu_loops(1,200 rounds)",
            "i32/i64 ALU, shifts, clz/ctz/popcnt, select & div_u/rem_u",
            true,
        ),
        "call_frames_recursion" => (
            250,
            "call_frames_recursion(tak+mutual)",
            "Takeuchi 3-arg tree recursion, mutual recursion & 6-arg ABI frames",
            true,
        ),
        "sfi_mem_streaming" => (
            55,
            "sfi_mem_streaming(4 KiB SFI)",
            "4x-unrolled offset Adler-32 + signed sub-word load16_s/store16 SFI stream",
            true,
        ),
        "blake2s_rot_spill" => (
            24,
            "blake2s_rot_spill(1 KiB 32-local)",
            "RFC 7693 Blake2s-256 32-local state (v0..v15, m0..m15) & rotr",
            true,
        ),
        "cfg_branch_sort" => (
            44,
            "cfg_branch_sort(256 i32 + br_table)",
            "In-memory iterative Shellsort + W3C br_table 8-way switch",
            false,
        ),
        "ieee754_float_kernel" => (
            26,
            "ieee754_float_kernel(128 f64 x 12)",
            "Deterministic IEEE-754 f64 relaxation (div/sqrt/min/max) + NaN probe",
            false,
        ),
        "simd_v128_kernel" => (
            24,
            "simd_v128_kernel(2 KiB v128 x 16)",
            "W3C v128 i32x4 + i8x16 vector kernel over salted linear memory",
            false,
        ),
        "decode_validate_compile" => (
            2_600,
            "decode_validate_compile(65-fn 22 KiB Wasm)",
            "Binary .wasm LEB128 decode + polymorphic stack validation + x86-64 JIT compile",
            true,
        ),
        "adversarial_wasm_torture" => (
            24,
            "adversarial_wasm_torture(48-local + CFG + SFI)",
            "48-local spill ring, nested CFG diamonds, sub-word SFI loads/stores, signed div_s/rem_s & 6-arg calls",
            true,
        ),
        _ => panic!("unknown workload {slug}"),
    }
}

fn measure_delta<F: FnMut(usize)>(pmu: Option<&UserInsnCounter>, mut f: F) -> (Option<u64>, u64) {
    for r in 0..3 {
        f(r);
    }
    let insns = pmu.and_then(|counter| {
        let c1 = counter.measure(|| f(0))?;
        let c5 = counter.measure(|| {
            for r in 0..5 {
                f(r);
            }
        })?;
        Some(c5.saturating_sub(c1) / 4)
    });

    let mut cyc_samples = Vec::with_capacity(15);
    for _ in 0..15 {
        let t0 = rdtsc_cycles();
        f(0);
        let d1 = rdtsc_cycles().saturating_sub(t0);

        let t1 = rdtsc_cycles();
        for r in 0..5 {
            f(r);
        }
        let d5 = rdtsc_cycles().saturating_sub(t1);
        cyc_samples.push(d5.saturating_sub(d1) / 4);
    }
    (insns, median_u64(cyc_samples))
}

fn count_lines_in_dir(dir: &Path, exts: &[&str]) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                total += count_lines_in_dir(&p, exts);
            } else if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                if exts.contains(&ext) {
                    if let Ok(txt) = fs::read_to_string(&p) {
                        total += txt.lines().count() as u64;
                    }
                }
            }
        }
    }
    total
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

fn find_valgrind() -> (PathBuf, Option<PathBuf>) {
    for d in ["/usr/bin/valgrind", "/usr/local/bin/valgrind"] {
        let p = PathBuf::from(d);
        if p.is_file() {
            return (p, None);
        }
    }
    let fb = PathBuf::from("/mnt/data/tools/valgrind_root/usr/bin/valgrind");
    if fb.is_file() {
        return (
            fb,
            Some(PathBuf::from(
                "/mnt/data/tools/valgrind_root/usr/libexec/valgrind",
            )),
        );
    }
    panic!("valgrind binary not found for Cachegrind Boss Line measurement");
}

fn run_cachegrind_13(
    ratchet_bin: &Path,
    repo_root: &Path,
    engine: &str,
    workload: &str,
    reps: usize,
    out_file: &Path,
) -> ([i64; 13], bool, bool) {
    let (vg, vg_lib) = find_valgrind();
    let setarch = Path::new("/usr/bin/setarch");
    let setarch_ok = setarch.is_file()
        && Command::new(setarch)
            .args(["x86_64", "-R", "/bin/true"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
    let mut cmd = if setarch_ok {
        let mut c = Command::new(setarch);
        c.arg("x86_64").arg("-R").arg(&vg);
        c
    } else {
        Command::new(&vg)
    };
    cmd.current_dir(repo_root)
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .env("HOME", "/tmp")
        .env("TMPDIR", "/tmp")
        .env("LC_ALL", "C")
        .env(
            "VERIFIED_WASM_LIB_PATH",
            repo_root.join("libverified_wasm.so"),
        );
    if let Some(lib_dir) = vg_lib {
        cmd.env("VALGRIND_LIB", lib_dir);
    }
    let out = cmd
        .arg("--tool=cachegrind")
        .arg("--smc-check=all-non-file")
        .arg("--cache-sim=yes")
        .arg("--branch-sim=yes")
        .arg("--I1=32768,8,64")
        .arg("--D1=32768,8,64")
        .arg("--LL=8388608,16,64")
        .arg(format!("--cachegrind-out-file={}", out_file.display()))
        .arg(ratchet_bin)
        .arg("--engine")
        .arg(engine)
        .arg("--workload")
        .arg(workload)
        .arg("--reps")
        .arg(reps.to_string())
        .arg("--salt")
        .arg(BENCH_SALT_HEX)
        .output()
        .expect("spawn valgrind cachegrind");
    assert!(
        out.status.success(),
        "Cachegrind failed on {engine} {workload} K={reps}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout_s = String::from_utf8_lossy(&out.stdout);
    let last_ln = stdout_s.trim().lines().last().unwrap_or("{}");
    let vjson: serde_json::Value = serde_json::from_str(last_ln).unwrap();
    let proved = vjson
        .get("proved_core")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let winch_fb = vjson
        .get("winch_scalar_simd_fallback")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let cg_txt = fs::read_to_string(out_file).expect("read cachegrind out");
    let _ = fs::remove_file(out_file);
    for ln in cg_txt.lines() {
        if let Some(rest) = ln.strip_prefix("summary:") {
            let nums: Vec<i64> = rest
                .split_whitespace()
                .map(|t| t.parse::<i64>().unwrap())
                .collect();
            assert_eq!(nums.len(), 13);
            let mut arr = [0i64; 13];
            arr.copy_from_slice(&nums);
            return (arr, proved, winch_fb);
        }
    }
    panic!("Cachegrind output missing summary: line");
}

fn cg_virtual_cycles_from_vec(d: &[i64; 13]) -> (u64, u64, u64, u64, u64) {
    let ir = d[0].max(0) as u64;
    let l1_misses = ((d[1] - d[2]).max(0) + (d[4] - d[5]).max(0) + (d[7] - d[8]).max(0)) as u64;
    let ll_misses = (d[2].max(0) + d[5].max(0) + d[8].max(0)) as u64;
    let branch_mispreds = (d[10].max(0) + d[12].max(0)) as u64;
    let vcyc = ir + 5 * l1_misses + 50 * ll_misses + 10 * branch_mispreds;
    (vcyc, ir, l1_misses, ll_misses, branch_mispreds)
}

const WINCH_SIMD_NOTE: &str = "Winch 29.0 lacks native 0xFD i32x4/i8x16 lane ALU codegen; measured via bit-exact scalar-lane Wasm fallback while VerifiedWasm, wasmi, and Cranelift execute identical v128 .wasm bytes.";

fn measure_all_cachegrind(
    ratchet_bin: &Path,
    repo_root: &Path,
) -> BTreeMap<String, CachegrindEngineScoreboard> {
    let engines = [
        "verified_jit",
        "verified_interp",
        "wasmi",
        "wasmtime_winch",
        "wasmtime_cranelift",
    ];
    // Build CI-canonical non-`bench-engines` `ratchet_runner` so `verified_jit` matches `verify_submission.py` +-0!
    let ci_target = env::temp_dir().join("vwasm-ci-rr-target");
    let st = Command::new("cargo")
        .current_dir(repo_root)
        .env("CARGO_TARGET_DIR", &ci_target)
        .args(["build", "--release", "--locked", "-p", "verified-wasm", "--bin", "ratchet_runner"])
        .status()
        .expect("build CI-canonical ratchet_runner");
    assert!(st.success(), "cargo build CI-canonical ratchet_runner failed");
    let ci_rr_src = ci_target.join("release/ratchet_runner");

    let usable_shm = {
        #[cfg(target_os = "linux")]
        {
            let c_shm = std::ffi::CString::new("/dev/shm").unwrap();
            let mut vfs: libc::statvfs = unsafe { std::mem::zeroed() };
            if Path::new("/dev/shm").is_dir() && unsafe { libc::statvfs(c_shm.as_ptr(), &mut vfs) } == 0 {
                let noexec = (vfs.f_flag & (libc::ST_NOEXEC as libc::c_ulong)) != 0;
                let free_b = (vfs.f_bavail as u128).saturating_mul(vfs.f_frsize as u128);
                !noexec && free_b >= (256u128 * 1024 * 1024)
            } else {
                false
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    };
    let tmp_base = if usable_shm {
        PathBuf::from("/dev/shm")
    } else {
        let fb = PathBuf::from("/tmp/shm");
        let _ = fs::create_dir_all(&fb);
        if fb.is_dir() { fb } else { env::temp_dir() }
    };
    let work_dir = tmp_base.join(format!("vwasm-cg8-{:016x}", 0x2026_1220u64 ^ u64::from(std::process::id())));
    let _ = fs::remove_dir_all(&work_dir);
    fs::create_dir_all(&work_dir).unwrap();
    let ci_rr = work_dir.join("ratchet_runner");
    let bench_rr = work_dir.join("bench_rr_full_");
    let fixed_so = work_dir.join("libverified_wasm.so");
    fs::copy(&ci_rr_src, &ci_rr).unwrap();
    fs::copy(ratchet_bin, &bench_rr).unwrap();
    fs::copy(repo_root.join("lib/libverified_wasm.so"), &fixed_so).unwrap();

    let mut jobs = Vec::new();
    for &e in &engines {
        for (w_idx, &w) in WORKLOAD_SLUGS.iter().enumerate() {
            for &k in &[1usize, 5usize] {
                jobs.push((e, w, w_idx, k));
            }
        }
    }

    let results_mutex = std::sync::Mutex::new(
        BTreeMap::<(String, String, usize), ([i64; 13], bool, bool)>::new(),
    );
    let idx_atomic = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for worker_id in 0..4 {
            let jobs_ref = &jobs;
            let idx_ref = &idx_atomic;
            let res_ref = &results_mutex;
            let wd = &work_dir;
            let ci_rr_ref = &ci_rr;
            let bench_rr_ref = &bench_rr;
            s.spawn(move || {
                let _ = worker_id;
                loop {
                    let j = idx_ref.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if j >= jobs_ref.len() {
                        break;
                    }
                    let (e, w, w_idx, k) = jobs_ref[j];
                    let out_f = if e == "verified_jit" {
                        wd.join(format!("cg_{w_idx:02}_k{k}.out"))
                    } else {
                        wd.join(format!("cg_{e}_{w_idx:02}_k{k}.out"))
                    };
                    let rr_bin = if e == "verified_jit" || e == "verified_interp" {
                        ci_rr_ref
                    } else {
                        bench_rr_ref
                    };
                    let val = run_cachegrind_13(rr_bin, wd, e, w, k, &out_f);
                    res_ref
                        .lock()
                        .unwrap()
                        .insert((e.to_string(), w.to_string(), k), val);
                }
            });
        }
    });
    let _ = fs::remove_dir_all(&work_dir);
    let raw = results_mutex.into_inner().unwrap();

    let mut out_map = BTreeMap::new();
    for &e in &engines {
        let mut wl_map = BTreeMap::new();
        let mut scores = Vec::new();
        for &w in &WORKLOAD_SLUGS {
            let (wu, _, _, _) = workload_meta(w);
            let (v1, proved, winch_fb) = raw[&(e.to_string(), w.to_string(), 1)];
            let (v5, _, _) = raw[&(e.to_string(), w.to_string(), 5)];
            let (k1_vcyc, k1_ir, _, _, _) = cg_virtual_cycles_from_vec(&v1);
            let mut d = [0i64; 13];
            for idx in 0..13 {
                d[idx] = v5[idx] - v1[idx];
            }
            let (cyc4, ir4, l1_4, ll_4, bm_4) = cg_virtual_cycles_from_vec(&d);
            let vcycles_per_rep = cyc4 / 4;
            let score = vcycles_per_rep / wu;
            scores.push((w.to_string(), score));
            wl_map.insert(
                w.to_string(),
                CachegrindWorkloadScore {
                    score,
                    vcycles_per_rep,
                    ir_per_rep: ir4 / 4,
                    l1_misses_per_rep: l1_4 / 4,
                    ll_misses_per_rep: ll_4 / 4,
                    branch_mispreds_per_rep: bm_4 / 4,
                    k1_ir,
                    k1_vcycles: k1_vcyc,
                    work_units: wu,
                    proved_core: proved,
                    note: if winch_fb {
                        Some(WINCH_SIMD_NOTE.to_string())
                    } else {
                        None
                    },
                },
            );
        }
        let mean_9 = scores.iter().map(|(_, s)| *s).sum::<u64>() / 9;
        let mut sorted_q = scores.clone();
        sorted_q.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let (worst_workload, worst_9) = sorted_q[0].clone();
        let universal_score = (mean_9 + worst_9) / 2;
        let bottleneck_queue = sorted_q.into_iter().map(|(w, _)| w).collect();
        out_map.insert(
            e.to_string(),
            CachegrindEngineScoreboard {
                universal_score,
                mean_9,
                worst_9,
                worst_workload,
                bottleneck_queue,
                workloads: wl_map,
            },
        );
    }
    out_map
}

struct PreparedVw {
    proved: Option<(Instance, ExecMode)>,
    stub_mod: Option<Module>,
}

impl PreparedVw {
    fn new(wasm: &[u8], mode: ExecMode) -> Self {
        let eng = Engine::new(Config {
            exec_mode: mode,
            ..Config::rattle_seed_core_no_wasmi()
        })
        .unwrap();
        match Module::validate(&eng, wasm) {
            Ok(m) => {
                let inst = Instance::instantiate(&m).unwrap();
                Self {
                    proved: Some((inst, mode)),
                    stub_mod: None,
                }
            }
            Err(Error::UnverifiedSocketDisabled { .. }) => {
                let teng = Engine::new(Config::ship_of_theseus_full_w3c()).unwrap();
                let sm = Module::validate(&teng, wasm).unwrap();
                Self {
                    proved: None,
                    stub_mod: Some(sm),
                }
            }
            Err(e) => panic!("validate failed: {e:?}"),
        }
    }

    fn call_with_mem(&mut self, mem_write: Option<(u32, &[u8])>, export: &str, args: &[Value]) -> Value {
        if let Some((ref mut inst, mode)) = self.proved {
            if let Some((off, b)) = mem_write {
                inst.write_memory(off, b).unwrap();
            }
            inst.call_metered_with_mode(export, args, CALL_FUEL, mode)
                .unwrap()
                .value
                .unwrap()
        } else {
            let mut inst = Instance::instantiate(self.stub_mod.as_ref().unwrap()).unwrap();
            if let Some((off, b)) = mem_write {
                inst.write_memory(off, b).unwrap();
            }
            inst.call_metered_with_mode(export, args, CALL_FUEL, ExecMode::Interpreter)
                .unwrap()
                .value
                .unwrap()
        }
    }
}

fn main() {
    let pinned = pin_current_thread_to_core(2);
    let pmu = UserInsnCounter::try_open();

    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let cur_exe = env::current_exe().expect("current_exe");
    let ratchet_bin = cur_exe.parent().unwrap().join("ratchet_runner");
    assert!(
        ratchet_bin.is_file(),
        "Build `ratchet_runner` with `--features verified-wasm/bench-engines` before running `bench_compare`"
    );

    println!("Running 90-invocation deterministic Valgrind Cachegrind Stage-2 Universal matrix...");
    let cg_map = measure_all_cachegrind(&ratchet_bin, repo_root);

    let blake_wasm = wat::parse_str(WAT_BLAKE2S).unwrap();
    let vw_eng = Engine::new(Config::rattle_seed_core_no_wasmi()).expect("VerifiedWasm engine load");
    let vw_lib_kb = verified_wasm::ffi::get_lib()
        .ok()
        .and_then(|l| fs::metadata(&l.path).ok())
        .map(|m| m.len() / 1024)
        .unwrap_or(0);
    let tcb_loc = count_lines_in_dir(&repo_root.join("spec/src"), &["antt"])
        + count_lines_in_dir(&repo_root.join("jit_proofs/src"), &["antt"])
        + count_lines_in_dir(&repo_root.join("lemmas/src"), &["antt"])
        + count_lines_in_dir(&repo_root.join("bricks/sockets/src"), &["antt"])
        + count_lines_in_dir(&repo_root.join("crates/verified_wasm_core"), &["rt", "antt"])
        + count_lines_in_dir(&repo_root.join("crates/verified_wasm_verdict"), &["rt", "antt"]);

    let mut wasmi_cfg = wasmi::Config::default();
    wasmi_cfg.consume_fuel(true);
    wasmi_cfg.floats(true);
    wasmi_cfg.wasm_simd(true);
    let wasmi_eng = wasmi::Engine::new(&wasmi_cfg);

    let mut winch_cfg = wasmtime::Config::new();
    winch_cfg.strategy(wasmtime::Strategy::Winch);
    winch_cfg.consume_fuel(true);
    winch_cfg.wasm_simd(true);
    let winch_eng = wasmtime::Engine::new(&winch_cfg).expect("Winch engine");

    let mut clift_cfg = wasmtime::Config::new();
    clift_cfg.strategy(wasmtime::Strategy::Cranelift);
    clift_cfg.cranelift_opt_level(wasmtime::OptLevel::Speed);
    clift_cfg.consume_fuel(true);
    clift_cfg.wasm_simd(true);
    let clift_eng = wasmtime::Engine::new(&clift_cfg).expect("Cranelift engine");

    let iters_val = 2_000usize;
    let total_mb = (blake_wasm.len() * iters_val) as f64 / (1024.0 * 1024.0);

    let t0 = Instant::now();
    for _ in 0..iters_val {
        let _ = Module::validate(&vw_eng, &blake_wasm).unwrap();
    }
    let vw_val_mbs = total_mb / t0.elapsed().as_secs_f64();

    let t0 = Instant::now();
    for _ in 0..iters_val {
        wasmi::Module::validate(&wasmi_eng, &blake_wasm).unwrap();
    }
    let wasmi_val_mbs = total_mb / t0.elapsed().as_secs_f64();

    let t0 = Instant::now();
    for _ in 0..iters_val {
        wasmtime::Module::validate(&clift_eng, &blake_wasm).unwrap();
    }
    let wt_val_mbs = total_mb / t0.elapsed().as_secs_f64();

    let vw_mod_b = Module::validate(&vw_eng, &blake_wasm).unwrap();
    let t0 = Instant::now();
    for _ in 0..200 {
        let _ = Instance::instantiate(&vw_mod_b).unwrap();
    }
    let vw_compile_us = t0.elapsed().as_secs_f64() * 1e6 / 200.0;

    let t0 = Instant::now();
    for _ in 0..200 {
        let _ = wasmi::Module::new(&wasmi_eng, &blake_wasm).unwrap();
    }
    let wasmi_compile_us = t0.elapsed().as_secs_f64() * 1e6 / 200.0;

    let t0 = Instant::now();
    for _ in 0..200 {
        let _ = wasmtime::Module::new(&winch_eng, &blake_wasm).unwrap();
    }
    let winch_compile_us = t0.elapsed().as_secs_f64() * 1e6 / 200.0;

    let t0 = Instant::now();
    for _ in 0..200 {
        let _ = wasmtime::Module::new(&clift_eng, &blake_wasm).unwrap();
    }
    let clift_compile_us = t0.elapsed().as_secs_f64() * 1e6 / 200.0;

    let (sample_bundle, _, _) = build_salted_compile_bundle(rep_salt(BENCH_SALT, 0));
    let compile_bundle_wasm_bytes = sample_bundle.len();

    println!("Measuring pinned-core hardware PMU (K=5 - K=1)/4 across all 9 workloads...");
    let mut workload_results = Vec::with_capacity(9);

    for &slug in &WORKLOAD_SLUGS {
        let (wu, label, _, proved_day0) = workload_meta(slug);
        let mut wl_note: Option<String> = None;
        let (exp_hex, (ii, ic), (ji, jc), (wmi, wmc), (wni, wnc), (cli, clc)) = match slug {
            "int_alu_loops" => {
                let wasm = wat::parse_str(WAT_INT_ALU_LOOPS).unwrap();
                let slots: Vec<(u64, i64)> = (0..NUM_REP_SLOTS)
                    .map(|r| {
                        let seed = rep_salt(BENCH_SALT, r) ^ 0xA5A5_5A5A_F0F0_0F0F;
                        (seed, reference_int_alu_loops(seed, 1_200))
                    })
                    .collect();
                let mut vwi = PreparedVw::new(&wasm, ExecMode::Interpreter);
                let mut vwj = PreparedVw::new(&wasm, ExecMode::VerifiedJit);

                let wm = wasmi::Module::new(&wasmi_eng, &wasm).unwrap();
                let mut ws = wasmi::Store::new(&wasmi_eng, ());
                ws.set_fuel(CALL_FUEL).unwrap();
                let wi = wasmi::Linker::<()>::new(&wasmi_eng).instantiate(&mut ws, &wm).unwrap().start(&mut ws).unwrap();
                let wf = wi.get_typed_func::<(i64, i32), i64>(&ws, "int_alu_loops").unwrap();

                let wnm = wasmtime::Module::new(&winch_eng, &wasm).unwrap();
                let mut wns = wasmtime::Store::new(&winch_eng, ());
                wns.set_fuel(CALL_FUEL).unwrap();
                let wni_i = wasmtime::Instance::new(&mut wns, &wnm, &[]).unwrap();
                let wnf = wni_i.get_typed_func::<(i64, i32), i64>(&mut wns, "int_alu_loops").unwrap();

                let clm = wasmtime::Module::new(&clift_eng, &wasm).unwrap();
                let mut cls = wasmtime::Store::new(&clift_eng, ());
                cls.set_fuel(CALL_FUEL).unwrap();
                let cli_i = wasmtime::Instance::new(&mut cls, &clm, &[]).unwrap();
                let clf = cli_i.get_typed_func::<(i64, i32), i64>(&mut cls, "int_alu_loops").unwrap();

                (
                    format!("0x{:016x}", slots[0].1 as u64),
                    measure_delta(pmu.as_ref(), |r| {
                        let (seed, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwi.call_with_mem(None, "int_alu_loops", &[Value::I64(black_box(seed as i64)), Value::I32(1200)]), Value::I64(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (seed, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwj.call_with_mem(None, "int_alu_loops", &[Value::I64(black_box(seed as i64)), Value::I32(1200)]), Value::I64(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (seed, exp) = slots[r % NUM_REP_SLOTS];
                        ws.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wf.call(&mut ws, (black_box(seed as i64), 1200)).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (seed, exp) = slots[r % NUM_REP_SLOTS];
                        wns.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wnf.call(&mut wns, (black_box(seed as i64), 1200)).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (seed, exp) = slots[r % NUM_REP_SLOTS];
                        cls.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(clf.call(&mut cls, (black_box(seed as i64), 1200)).unwrap(), exp);
                    }),
                )
            }
            "call_frames_recursion" => {
                let wasm = wat::parse_str(WAT_CALL_FRAMES_RECURSION).unwrap();
                let slots: Vec<(i32, i32)> = (0..NUM_REP_SLOTS)
                    .map(|r| {
                        let s_lo = (rep_salt(BENCH_SALT, r) as i32) ^ 0x3C6E_F372;
                        (s_lo, reference_call_frames_recursion(s_lo))
                    })
                    .collect();
                let mut vwi = PreparedVw::new(&wasm, ExecMode::Interpreter);
                let mut vwj = PreparedVw::new(&wasm, ExecMode::VerifiedJit);

                let wm = wasmi::Module::new(&wasmi_eng, &wasm).unwrap();
                let mut ws = wasmi::Store::new(&wasmi_eng, ());
                ws.set_fuel(CALL_FUEL).unwrap();
                let wi = wasmi::Linker::<()>::new(&wasmi_eng).instantiate(&mut ws, &wm).unwrap().start(&mut ws).unwrap();
                let wf = wi.get_typed_func::<i32, i32>(&ws, "call_frames_recursion").unwrap();

                let wnm = wasmtime::Module::new(&winch_eng, &wasm).unwrap();
                let mut wns = wasmtime::Store::new(&winch_eng, ());
                wns.set_fuel(CALL_FUEL).unwrap();
                let wni_i = wasmtime::Instance::new(&mut wns, &wnm, &[]).unwrap();
                let wnf = wni_i.get_typed_func::<i32, i32>(&mut wns, "call_frames_recursion").unwrap();

                let clm = wasmtime::Module::new(&clift_eng, &wasm).unwrap();
                let mut cls = wasmtime::Store::new(&clift_eng, ());
                cls.set_fuel(CALL_FUEL).unwrap();
                let cli_i = wasmtime::Instance::new(&mut cls, &clm, &[]).unwrap();
                let clf = cli_i.get_typed_func::<i32, i32>(&mut cls, "call_frames_recursion").unwrap();

                (
                    format!("0x{:08x}", slots[0].1 as u32),
                    measure_delta(pmu.as_ref(), |r| {
                        let (s_lo, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwi.call_with_mem(None, "call_frames_recursion", &[Value::I32(black_box(s_lo))]), Value::I32(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (s_lo, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwj.call_with_mem(None, "call_frames_recursion", &[Value::I32(black_box(s_lo))]), Value::I32(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (s_lo, exp) = slots[r % NUM_REP_SLOTS];
                        ws.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wf.call(&mut ws, black_box(s_lo)).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (s_lo, exp) = slots[r % NUM_REP_SLOTS];
                        wns.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wnf.call(&mut wns, black_box(s_lo)).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (s_lo, exp) = slots[r % NUM_REP_SLOTS];
                        cls.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(clf.call(&mut cls, black_box(s_lo)).unwrap(), exp);
                    }),
                )
            }
            "sfi_mem_streaming" => {
                let wasm = wat::parse_str(WAT_SFI_MEM_STREAMING).unwrap();
                let slots: Vec<(Vec<u8>, i32)> = (0..NUM_REP_SLOTS)
                    .map(|r| {
                        let payload = make_salted_bytes(rep_salt(BENCH_SALT, r) ^ 0x11E6_0398, 4_096);
                        let (exp, _) = reference_sfi_mem_streaming(&payload);
                        (payload, exp)
                    })
                    .collect();
                let mut vwi = PreparedVw::new(&wasm, ExecMode::Interpreter);
                let mut vwj = PreparedVw::new(&wasm, ExecMode::VerifiedJit);

                let wm = wasmi::Module::new(&wasmi_eng, &wasm).unwrap();
                let mut ws = wasmi::Store::new(&wasmi_eng, ());
                ws.set_fuel(CALL_FUEL).unwrap();
                let wi = wasmi::Linker::<()>::new(&wasmi_eng).instantiate(&mut ws, &wm).unwrap().start(&mut ws).unwrap();
                let wm_mem = wi.get_memory(&ws, "memory").unwrap();
                let wf = wi.get_typed_func::<(i32, i32, i32), i32>(&ws, "sfi_mem_streaming").unwrap();

                let wnm = wasmtime::Module::new(&winch_eng, &wasm).unwrap();
                let mut wns = wasmtime::Store::new(&winch_eng, ());
                wns.set_fuel(CALL_FUEL).unwrap();
                let wni_i = wasmtime::Instance::new(&mut wns, &wnm, &[]).unwrap();
                let wn_mem = wni_i.get_memory(&mut wns, "memory").unwrap();
                let wnf = wni_i.get_typed_func::<(i32, i32, i32), i32>(&mut wns, "sfi_mem_streaming").unwrap();

                let clm = wasmtime::Module::new(&clift_eng, &wasm).unwrap();
                let mut cls = wasmtime::Store::new(&clift_eng, ());
                cls.set_fuel(CALL_FUEL).unwrap();
                let cli_i = wasmtime::Instance::new(&mut cls, &clm, &[]).unwrap();
                let cl_mem = cli_i.get_memory(&mut cls, "memory").unwrap();
                let clf = cli_i.get_typed_func::<(i32, i32, i32), i32>(&mut cls, "sfi_mem_streaming").unwrap();

                (
                    format!("0x{:08x}", slots[0].1 as u32),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwi.call_with_mem(Some((0, p)), "sfi_mem_streaming", &[Value::I32(0), Value::I32(4096), Value::I32(4096)]), Value::I32(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwj.call_with_mem(Some((0, p)), "sfi_mem_streaming", &[Value::I32(0), Value::I32(4096), Value::I32(4096)]), Value::I32(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        wm_mem.write(&mut ws, 0, p).unwrap();
                        ws.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wf.call(&mut ws, (0, 4096, 4096)).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        wn_mem.write(&mut wns, 0, p).unwrap();
                        wns.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wnf.call(&mut wns, (0, 4096, 4096)).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        cl_mem.write(&mut cls, 0, p).unwrap();
                        cls.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(clf.call(&mut cls, (0, 4096, 4096)).unwrap(), exp);
                    }),
                )
            }
            "blake2s_rot_spill" => {
                let wasm = wat::parse_str(build_wat_blake2s_rot_spill()).unwrap();
                let mut vwi = PreparedVw::new(&wasm, ExecMode::Interpreter);
                let mut vwj = PreparedVw::new(&wasm, ExecMode::VerifiedJit);

                let wm = wasmi::Module::new(&wasmi_eng, &wasm).unwrap();
                let mut ws = wasmi::Store::new(&wasmi_eng, ());
                ws.set_fuel(CALL_FUEL).unwrap();
                let wi = wasmi::Linker::<()>::new(&wasmi_eng).instantiate(&mut ws, &wm).unwrap().start(&mut ws).unwrap();
                let wm_mem = wi.get_memory(&ws, "memory").unwrap();
                let wf = wi.get_typed_func::<(i32, i32, i32), i32>(&ws, "blake2s_256").unwrap();

                let wnm = wasmtime::Module::new(&winch_eng, &wasm).unwrap();
                let mut wns = wasmtime::Store::new(&winch_eng, ());
                wns.set_fuel(CALL_FUEL).unwrap();
                let wni_i = wasmtime::Instance::new(&mut wns, &wnm, &[]).unwrap();
                let wn_mem = wni_i.get_memory(&mut wns, "memory").unwrap();
                let wnf = wni_i.get_typed_func::<(i32, i32, i32), i32>(&mut wns, "blake2s_256").unwrap();

                let clm = wasmtime::Module::new(&clift_eng, &wasm).unwrap();
                let mut cls = wasmtime::Store::new(&clift_eng, ());
                cls.set_fuel(CALL_FUEL).unwrap();
                let cli_i = wasmtime::Instance::new(&mut cls, &clm, &[]).unwrap();
                let cl_mem = cli_i.get_memory(&mut cls, "memory").unwrap();
                let clf = cli_i.get_typed_func::<(i32, i32, i32), i32>(&mut cls, "blake2s_256").unwrap();

                let slots: Vec<(Vec<u8>, i32)> = (0..NUM_REP_SLOTS)
                    .map(|r| {
                        let p = make_salted_bytes(rep_salt(BENCH_SALT, r) ^ 0x6A09_E667, 1_024);
                        cl_mem.write(&mut cls, 256, &p).unwrap();
                        cls.set_fuel(CALL_FUEL).unwrap();
                        let exp = clf.call(&mut cls, (256, 1024, 128)).unwrap();
                        (p, exp)
                    })
                    .collect();

                (
                    format!("0x{:08x}", slots[0].1 as u32),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwi.call_with_mem(Some((256, p)), "blake2s_256", &[Value::I32(256), Value::I32(1024), Value::I32(128)]), Value::I32(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwj.call_with_mem(Some((256, p)), "blake2s_256", &[Value::I32(256), Value::I32(1024), Value::I32(128)]), Value::I32(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        wm_mem.write(&mut ws, 256, p).unwrap();
                        ws.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wf.call(&mut ws, (256, 1024, 128)).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        wn_mem.write(&mut wns, 256, p).unwrap();
                        wns.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wnf.call(&mut wns, (256, 1024, 128)).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        cl_mem.write(&mut cls, 256, p).unwrap();
                        cls.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(clf.call(&mut cls, (256, 1024, 128)).unwrap(), exp);
                    }),
                )
            }
            "cfg_branch_sort" => {
                let sort_wasm = wat::parse_str(WAT_CFG_SHELLSORT).unwrap();
                let br_wasm = wat::parse_str(WAT_CFG_BR_TABLE).unwrap();
                let slots: Vec<(Vec<u8>, i32, i32)> = (0..NUM_REP_SLOTS)
                    .map(|r| {
                        let (vals, bytes) = make_salted_i32s(rep_salt(BENCH_SALT, r), 256);
                        let (es, eb, _) = reference_cfg_branch_sort(&vals);
                        (bytes, es, eb)
                    })
                    .collect();
                let mut vwi_s = PreparedVw::new(&sort_wasm, ExecMode::Interpreter);
                let mut vwi_b = PreparedVw::new(&br_wasm, ExecMode::Interpreter);
                let mut vwj_s = PreparedVw::new(&sort_wasm, ExecMode::VerifiedJit);
                let mut vwj_b = PreparedVw::new(&br_wasm, ExecMode::VerifiedJit);

                let wm_s = wasmi::Module::new(&wasmi_eng, &sort_wasm).unwrap();
                let wm_b = wasmi::Module::new(&wasmi_eng, &br_wasm).unwrap();
                let mut ws = wasmi::Store::new(&wasmi_eng, ());
                ws.set_fuel(CALL_FUEL).unwrap();
                let linker = wasmi::Linker::<()>::new(&wasmi_eng);
                let wi_s = linker.instantiate(&mut ws, &wm_s).unwrap().start(&mut ws).unwrap();
                let wi_b = linker.instantiate(&mut ws, &wm_b).unwrap().start(&mut ws).unwrap();
                let wm_ms = wi_s.get_memory(&ws, "memory").unwrap();
                let wm_mb = wi_b.get_memory(&ws, "memory").unwrap();
                let wf_s = wi_s.get_typed_func::<(i32, i32, i32), i32>(&ws, "cfg_shellsort").unwrap();
                let wf_b = wi_b.get_typed_func::<(i32, i32), i32>(&ws, "cfg_br_table").unwrap();

                let wnm_s = wasmtime::Module::new(&winch_eng, &sort_wasm).unwrap();
                let wnm_b = wasmtime::Module::new(&winch_eng, &br_wasm).unwrap();
                let mut wns = wasmtime::Store::new(&winch_eng, ());
                wns.set_fuel(CALL_FUEL).unwrap();
                let wni_s = wasmtime::Instance::new(&mut wns, &wnm_s, &[]).unwrap();
                let wni_b = wasmtime::Instance::new(&mut wns, &wnm_b, &[]).unwrap();
                let wn_ms = wni_s.get_memory(&mut wns, "memory").unwrap();
                let wn_mb = wni_b.get_memory(&mut wns, "memory").unwrap();
                let wnf_s = wni_s.get_typed_func::<(i32, i32, i32), i32>(&mut wns, "cfg_shellsort").unwrap();
                let wnf_b = wni_b.get_typed_func::<(i32, i32), i32>(&mut wns, "cfg_br_table").unwrap();

                let clm_s = wasmtime::Module::new(&clift_eng, &sort_wasm).unwrap();
                let clm_b = wasmtime::Module::new(&clift_eng, &br_wasm).unwrap();
                let mut cls = wasmtime::Store::new(&clift_eng, ());
                cls.set_fuel(CALL_FUEL).unwrap();
                let cli_s = wasmtime::Instance::new(&mut cls, &clm_s, &[]).unwrap();
                let cli_b = wasmtime::Instance::new(&mut cls, &clm_b, &[]).unwrap();
                let cl_ms = cli_s.get_memory(&mut cls, "memory").unwrap();
                let cl_mb = cli_b.get_memory(&mut cls, "memory").unwrap();
                let clf_s = cli_s.get_typed_func::<(i32, i32, i32), i32>(&mut cls, "cfg_shellsort").unwrap();
                let clf_b = cli_b.get_typed_func::<(i32, i32), i32>(&mut cls, "cfg_br_table").unwrap();

                (
                    format!("0x{:08x}", (slots[0].1 ^ slots[0].2) as u32),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref b, es, eb) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwi_s.call_with_mem(Some((0, b)), "cfg_shellsort", &[Value::I32(0), Value::I32(256), Value::I32(2048)]), Value::I32(es));
                        assert_eq!(vwi_b.call_with_mem(Some((0, b)), "cfg_br_table", &[Value::I32(0), Value::I32(256)]), Value::I32(eb));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref b, es, eb) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwj_s.call_with_mem(Some((0, b)), "cfg_shellsort", &[Value::I32(0), Value::I32(256), Value::I32(2048)]), Value::I32(es));
                        assert_eq!(vwj_b.call_with_mem(Some((0, b)), "cfg_br_table", &[Value::I32(0), Value::I32(256)]), Value::I32(eb));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref b, es, eb) = slots[r % NUM_REP_SLOTS];
                        wm_ms.write(&mut ws, 0, b).unwrap();
                        wm_mb.write(&mut ws, 0, b).unwrap();
                        ws.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wf_s.call(&mut ws, (0, 256, 2048)).unwrap(), es);
                        assert_eq!(wf_b.call(&mut ws, (0, 256)).unwrap(), eb);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref b, es, eb) = slots[r % NUM_REP_SLOTS];
                        wn_ms.write(&mut wns, 0, b).unwrap();
                        wn_mb.write(&mut wns, 0, b).unwrap();
                        wns.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wnf_s.call(&mut wns, (0, 256, 2048)).unwrap(), es);
                        assert_eq!(wnf_b.call(&mut wns, (0, 256)).unwrap(), eb);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref b, es, eb) = slots[r % NUM_REP_SLOTS];
                        cl_ms.write(&mut cls, 0, b).unwrap();
                        cl_mb.write(&mut cls, 0, b).unwrap();
                        cls.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(clf_s.call(&mut cls, (0, 256, 2048)).unwrap(), es);
                        assert_eq!(clf_b.call(&mut cls, (0, 256)).unwrap(), eb);
                    }),
                )
            }
            "ieee754_float_kernel" => {
                let wasm = wat::parse_str(WAT_IEEE754_FLOAT_KERNEL).unwrap();
                let slots: Vec<(Vec<u8>, i64)> = (0..NUM_REP_SLOTS)
                    .map(|r| {
                        let (fvals, bytes) = make_salted_f64s(rep_salt(BENCH_SALT, r), 128);
                        let (exp, _) = reference_ieee754_float_kernel(&fvals);
                        (bytes, exp)
                    })
                    .collect();
                let mut vwi = PreparedVw::new(&wasm, ExecMode::Interpreter);
                let mut vwj = PreparedVw::new(&wasm, ExecMode::VerifiedJit);

                let wm = wasmi::Module::new(&wasmi_eng, &wasm).unwrap();
                let mut ws = wasmi::Store::new(&wasmi_eng, ());
                ws.set_fuel(CALL_FUEL).unwrap();
                let wi = wasmi::Linker::<()>::new(&wasmi_eng).instantiate(&mut ws, &wm).unwrap().start(&mut ws).unwrap();
                let wm_mem = wi.get_memory(&ws, "memory").unwrap();
                let wf = wi.get_typed_func::<(i32, i32, i32, wasmi::core::F64), i64>(&ws, "ieee754_float_kernel").unwrap();

                let wnm = wasmtime::Module::new(&winch_eng, &wasm).unwrap();
                let mut wns = wasmtime::Store::new(&winch_eng, ());
                wns.set_fuel(CALL_FUEL).unwrap();
                let wni_i = wasmtime::Instance::new(&mut wns, &wnm, &[]).unwrap();
                let wn_mem = wni_i.get_memory(&mut wns, "memory").unwrap();
                let wnf = wni_i.get_typed_func::<(i32, i32, i32, f64), i64>(&mut wns, "ieee754_float_kernel").unwrap();

                let clm = wasmtime::Module::new(&clift_eng, &wasm).unwrap();
                let mut cls = wasmtime::Store::new(&clift_eng, ());
                cls.set_fuel(CALL_FUEL).unwrap();
                let cli_i = wasmtime::Instance::new(&mut cls, &clm, &[]).unwrap();
                let cl_mem = cli_i.get_memory(&mut cls, "memory").unwrap();
                let clf = cli_i.get_typed_func::<(i32, i32, i32, f64), i64>(&mut cls, "ieee754_float_kernel").unwrap();

                (
                    format!("0x{:016x}", slots[0].1 as u64),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref b, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwi.call_with_mem(Some((0, b)), "ieee754_float_kernel", &[Value::I32(0), Value::I32(128), Value::I32(1024), Value::F64Bits(0)]), Value::I64(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref b, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwj.call_with_mem(Some((0, b)), "ieee754_float_kernel", &[Value::I32(0), Value::I32(128), Value::I32(1024), Value::F64Bits(0)]), Value::I64(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref b, exp) = slots[r % NUM_REP_SLOTS];
                        wm_mem.write(&mut ws, 0, b).unwrap();
                        ws.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wf.call(&mut ws, (0, 128, 1024, wasmi::core::F64::from_float(0.0))).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref b, exp) = slots[r % NUM_REP_SLOTS];
                        wn_mem.write(&mut wns, 0, b).unwrap();
                        wns.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wnf.call(&mut wns, (0, 128, 1024, 0.0)).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref b, exp) = slots[r % NUM_REP_SLOTS];
                        cl_mem.write(&mut cls, 0, b).unwrap();
                        cls.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(clf.call(&mut cls, (0, 128, 1024, 0.0)).unwrap(), exp);
                    }),
                )
            }
            "simd_v128_kernel" => {
                let wasm = wat::parse_str(WAT_SIMD_V128_KERNEL).unwrap();
                let winch_wasm = wat::parse_str(WAT_SIMD_V128_WINCH_SCALAR_LANES).unwrap();
                let slots: Vec<(Vec<u8>, i32)> = (0..NUM_REP_SLOTS)
                    .map(|r| {
                        let p = make_salted_bytes(rep_salt(BENCH_SALT, r) ^ 0xFD00_0128, 2_048);
                        let (exp, _) = reference_simd_v128_kernel(&p);
                        (p, exp)
                    })
                    .collect();
                let mut vwi = PreparedVw::new(&wasm, ExecMode::Interpreter);
                let mut vwj = PreparedVw::new(&wasm, ExecMode::VerifiedJit);

                let wm = wasmi::Module::new(&wasmi_eng, &wasm).unwrap();
                let mut ws = wasmi::Store::new(&wasmi_eng, ());
                ws.set_fuel(CALL_FUEL).unwrap();
                let wi = wasmi::Linker::<()>::new(&wasmi_eng).instantiate(&mut ws, &wm).unwrap().start(&mut ws).unwrap();
                let wm_mem = wi.get_memory(&ws, "memory").unwrap();
                let wf = wi.get_typed_func::<(i32, i32, i32), i32>(&ws, "simd_v128_kernel").unwrap();

                let wnm = match wasmtime::Module::new(&winch_eng, &wasm) {
                    Ok(m) => m,
                    Err(_) => {
                        wl_note = Some(WINCH_SIMD_NOTE.to_string());
                        wasmtime::Module::new(&winch_eng, &winch_wasm).unwrap()
                    }
                };
                let mut wns = wasmtime::Store::new(&winch_eng, ());
                wns.set_fuel(CALL_FUEL).unwrap();
                let wni_i = wasmtime::Instance::new(&mut wns, &wnm, &[]).unwrap();
                let wn_mem = wni_i.get_memory(&mut wns, "memory").unwrap();
                let wnf = wni_i.get_typed_func::<(i32, i32, i32), i32>(&mut wns, "simd_v128_kernel").unwrap();

                let clm = wasmtime::Module::new(&clift_eng, &wasm).unwrap();
                let mut cls = wasmtime::Store::new(&clift_eng, ());
                cls.set_fuel(CALL_FUEL).unwrap();
                let cli_i = wasmtime::Instance::new(&mut cls, &clm, &[]).unwrap();
                let cl_mem = cli_i.get_memory(&mut cls, "memory").unwrap();
                let clf = cli_i.get_typed_func::<(i32, i32, i32), i32>(&mut cls, "simd_v128_kernel").unwrap();

                (
                    format!("0x{:08x}", slots[0].1 as u32),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwi.call_with_mem(Some((0, p)), "simd_v128_kernel", &[Value::I32(0), Value::I32(2048), Value::I32(2048)]), Value::I32(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwj.call_with_mem(Some((0, p)), "simd_v128_kernel", &[Value::I32(0), Value::I32(2048), Value::I32(2048)]), Value::I32(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        wm_mem.write(&mut ws, 0, p).unwrap();
                        ws.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wf.call(&mut ws, (0, 2048, 2048)).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        wn_mem.write(&mut wns, 0, p).unwrap();
                        wns.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wnf.call(&mut wns, (0, 2048, 2048)).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        cl_mem.write(&mut cls, 0, p).unwrap();
                        cls.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(clf.call(&mut cls, (0, 2048, 2048)).unwrap(), exp);
                    }),
                )
            }
            "decode_validate_compile" => {
                let slots: Vec<(Vec<u8>, i32, i32)> = (0..NUM_REP_SLOTS)
                    .map(|r| build_salted_compile_bundle(rep_salt(BENCH_SALT, r)))
                    .collect();
                let linker = wasmi::Linker::<()>::new(&wasmi_eng);
                (
                    format!("0x{:08x}", slots[0].2 as u32),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref bundle, arg, exp) = slots[r % NUM_REP_SLOTS];
                        let m = Module::validate(&vw_eng, black_box(bundle)).unwrap();
                        let mut inst = Instance::instantiate(&m).unwrap();
                        let rec = inst.call_metered_with_mode("entry", &[Value::I32(arg)], CALL_FUEL, ExecMode::Interpreter).unwrap();
                        assert!(rec.executed_by_proved_core);
                        assert_eq!(rec.value, Some(Value::I32(exp)));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref bundle, arg, exp) = slots[r % NUM_REP_SLOTS];
                        let m = Module::validate(&vw_eng, black_box(bundle)).unwrap();
                        let mut inst = Instance::instantiate(&m).unwrap();
                        let rec = inst.call_metered_with_mode("entry", &[Value::I32(arg)], CALL_FUEL, ExecMode::VerifiedJit).unwrap();
                        assert!(rec.executed_by_proved_core);
                        assert_eq!(rec.value, Some(Value::I32(exp)));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref bundle, arg, exp) = slots[r % NUM_REP_SLOTS];
                        let wm = wasmi::Module::new(&wasmi_eng, black_box(bundle)).unwrap();
                        let mut ws = wasmi::Store::new(&wasmi_eng, ());
                        ws.set_fuel(CALL_FUEL).unwrap();
                        let wi = linker.instantiate(&mut ws, &wm).unwrap().start(&mut ws).unwrap();
                        let wf = wi.get_typed_func::<i32, i32>(&ws, "entry").unwrap();
                        assert_eq!(wf.call(&mut ws, arg).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref bundle, arg, exp) = slots[r % NUM_REP_SLOTS];
                        let wnm = wasmtime::Module::new(&winch_eng, black_box(bundle)).unwrap();
                        let mut wns = wasmtime::Store::new(&winch_eng, ());
                        wns.set_fuel(CALL_FUEL).unwrap();
                        let wni_i = wasmtime::Instance::new(&mut wns, &wnm, &[]).unwrap();
                        let wnf = wni_i.get_typed_func::<i32, i32>(&mut wns, "entry").unwrap();
                        assert_eq!(wnf.call(&mut wns, arg).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref bundle, arg, exp) = slots[r % NUM_REP_SLOTS];
                        let clm = wasmtime::Module::new(&clift_eng, black_box(bundle)).unwrap();
                        let mut cls = wasmtime::Store::new(&clift_eng, ());
                        cls.set_fuel(CALL_FUEL).unwrap();
                        let cli_i = wasmtime::Instance::new(&mut cls, &clm, &[]).unwrap();
                        let clf = cli_i.get_typed_func::<i32, i32>(&mut cls, "entry").unwrap();
                        assert_eq!(clf.call(&mut cls, arg).unwrap(), exp);
                    }),
                )
            }
            "adversarial_wasm_torture" => {
                let wasm = wat::parse_str(build_wat_adversarial_wasm_torture()).unwrap();
                let slots: Vec<(Vec<u8>, i64)> = (0..NUM_REP_SLOTS)
                    .map(|r| {
                        let p = make_salted_bytes(rep_salt(BENCH_SALT, r) ^ 0xD1B5_4A32_D192_ED03, 512);
                        let (exp, _) = reference_adversarial_wasm_torture(&p);
                        (p, exp)
                    })
                    .collect();
                let mut vwi = PreparedVw::new(&wasm, ExecMode::Interpreter);
                let mut vwj = PreparedVw::new(&wasm, ExecMode::VerifiedJit);

                let wm = wasmi::Module::new(&wasmi_eng, &wasm).unwrap();
                let mut ws = wasmi::Store::new(&wasmi_eng, ());
                ws.set_fuel(CALL_FUEL).unwrap();
                let wi = wasmi::Linker::<()>::new(&wasmi_eng).instantiate(&mut ws, &wm).unwrap().start(&mut ws).unwrap();
                let wm_mem = wi.get_memory(&ws, "memory").unwrap();
                let wf = wi.get_typed_func::<(i32, i32, i32), i64>(&ws, "adversarial_wasm_torture").unwrap();

                let wnm = wasmtime::Module::new(&winch_eng, &wasm).unwrap();
                let mut wns = wasmtime::Store::new(&winch_eng, ());
                wns.set_fuel(CALL_FUEL).unwrap();
                let wni_i = wasmtime::Instance::new(&mut wns, &wnm, &[]).unwrap();
                let wn_mem = wni_i.get_memory(&mut wns, "memory").unwrap();
                let wnf = wni_i.get_typed_func::<(i32, i32, i32), i64>(&mut wns, "adversarial_wasm_torture").unwrap();

                let clm = wasmtime::Module::new(&clift_eng, &wasm).unwrap();
                let mut cls = wasmtime::Store::new(&clift_eng, ());
                cls.set_fuel(CALL_FUEL).unwrap();
                let cli_i = wasmtime::Instance::new(&mut cls, &clm, &[]).unwrap();
                let cl_mem = cli_i.get_memory(&mut cls, "memory").unwrap();
                let clf = cli_i.get_typed_func::<(i32, i32, i32), i64>(&mut cls, "adversarial_wasm_torture").unwrap();

                (
                    format!("0x{:016x}", slots[0].1 as u64),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwi.call_with_mem(Some((0, p)), "adversarial_wasm_torture", &[Value::I32(0), Value::I32(512), Value::I32(1024)]), Value::I64(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        assert_eq!(vwj.call_with_mem(Some((0, p)), "adversarial_wasm_torture", &[Value::I32(0), Value::I32(512), Value::I32(1024)]), Value::I64(exp));
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        wm_mem.write(&mut ws, 0, p).unwrap();
                        ws.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wf.call(&mut ws, (0, 512, 1024)).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        wn_mem.write(&mut wns, 0, p).unwrap();
                        wns.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(wnf.call(&mut wns, (0, 512, 1024)).unwrap(), exp);
                    }),
                    measure_delta(pmu.as_ref(), |r| {
                        let (ref p, exp) = slots[r % NUM_REP_SLOTS];
                        cl_mem.write(&mut cls, 0, p).unwrap();
                        cls.set_fuel(CALL_FUEL).unwrap();
                        assert_eq!(clf.call(&mut cls, (0, 512, 1024)).unwrap(), exp);
                    }),
                )
            }
            _ => unreachable!(),
        };

        workload_results.push(WorkloadResult {
            slug: slug.to_string(),
            workload: label.to_string(),
            work_units: wu,
            proved_core_day0: proved_day0,
            expected_result: exp_hex,
            note: wl_note,
            verified_wasm_jit_cg_score: cg_map["verified_jit"].workloads[slug].score,
            verified_wasm_interp_cg_score: cg_map["verified_interp"].workloads[slug].score,
            wasmi_cg_score: cg_map["wasmi"].workloads[slug].score,
            wasmtime_winch_cg_score: cg_map["wasmtime_winch"].workloads[slug].score,
            wasmtime_cranelift_cg_score: cg_map["wasmtime_cranelift"].workloads[slug].score,
            verified_wasm_interp_insns: ii,
            verified_wasm_interp_cycles: ic,
            verified_wasm_jit_insns: ji,
            verified_wasm_jit_cycles: jc,
            wasmi_insns: wmi,
            wasmi_cycles: wmc,
            wasmtime_winch_insns: wni,
            wasmtime_winch_cycles: wnc,
            wasmtime_cranelift_insns: cli,
            wasmtime_cranelift_cycles: clc,
        });
    }

    let jit_cg = &cg_map["verified_jit"];
    let interp_cg = &cg_map["verified_interp"];
    let wasmi_cg = &cg_map["wasmi"];
    let winch_cg = &cg_map["wasmtime_winch"];
    let clift_cg = &cg_map["wasmtime_cranelift"];

    let s = jit_cg.universal_score;
    let stretch_targets = StretchTargetsDoc {
        step_2pct_1x: ((s * 98) / 100).min(s - MIN_STEP_DELTA),
        leap_6pct_2x: ((s * 94) / 100).min(s - MIN_STEP_DELTA),
        architectural_15pct_4x: ((s * 85) / 100).min(s - MIN_STEP_DELTA),
    };

    let cranelift_exec_mean_8 = clift_cg
        .workloads
        .iter()
        .filter(|(k, _)| k.as_str() != "decode_validate_compile")
        .map(|(_, v)| v.score)
        .sum::<u64>()
        / 8;

    let mut boss_markers = BTreeMap::new();
    boss_markers.insert("verified_wasm_stage2_interp".into(), interp_cg.universal_score);
    boss_markers.insert("verified_wasm_day0_starter".into(), jit_cg.universal_score);
    boss_markers.insert("wasmtime_cranelift".into(), clift_cg.universal_score);
    boss_markers.insert("wasmi".into(), wasmi_cg.universal_score);
    boss_markers.insert("wasmtime_winch".into(), winch_cg.universal_score);
    boss_markers.insert("wasmtime_cranelift_exec_mean8".into(), cranelift_exec_mean_8);

    let workload_specs = WORKLOAD_SLUGS
        .iter()
        .map(|&slug| {
            let (wu, _, sub, proved_day0) = workload_meta(slug);
            WorkloadSpecDoc {
                slug: slug.to_string(),
                work_units: wu,
                subsystem: sub.to_string(),
                proved_day0,
            }
        })
        .collect();

    let universal_ratchet_stage2 = UniversalStage2Config {
        stage_id: "wasm-core20-x86-64-universal-9w-v2".into(),
        metric: "cg_universal_score".into(),
        formula: "(mean_9 + worst_9) // 2".into(),
        virtual_cycles_formula: "ir + 5 * l1_misses + 50 * ll_misses + 10 * branch_mispreds".into(),
        differential: "(K=5 - K=1) // 4".into(),
        canonical_salt: BENCH_SALT_HEX.into(),
        min_step_delta: MIN_STEP_DELTA,
        max_workload_regression_bps: MAX_WORKLOAD_REGRESSION_BPS,
        compile_bundle_wasm_bytes,
        day0_universal_score: jit_cg.universal_score,
        day0_mean_9: jit_cg.mean_9,
        day0_worst_9: jit_cg.worst_9,
        day0_worst_workload: jit_cg.worst_workload.clone(),
        day0_bottleneck_queue: jit_cg.bottleneck_queue.clone(),
        stretch_targets,
        boss_markers,
        workload_specs,
        engines: cg_map.clone(),
    };

    let report = BenchmarkReport {
        platform: "Linux x86_64 (AMD Ryzen 9 5900X)".into(),
        pinned_core: pinned,
        pmu_instructions_u_available: pmu.is_some(),
        universal_ratchet_stage2,
        engines: vec![
            EngineSummary {
                engine: "VerifiedWasm Stage 2 (Rattle Core-2.0 Interpreter, 154/270 proved)".into(),
                engine_id: "verified_interp".into(),
                universal_score: interp_cg.universal_score,
                mean_9: interp_cg.mean_9,
                worst_9: interp_cg.worst_9,
                worst_workload: interp_cg.worst_workload.clone(),
                validation_mb_per_s: (vw_val_mbs * 10.0).round() / 10.0,
                compile_latency_us: (vw_compile_us * 10.0).round() / 10.0,
                binary_or_lib_kb: vw_lib_kb,
                verified_tcb_loc: Some(tcb_loc),
            },
            EngineSummary {
                engine: "VerifiedWasm Stage 3 (Rattle Core-2.0 x86-64-v3 JIT, 154/270 proved)".into(),
                engine_id: "verified_jit".into(),
                universal_score: jit_cg.universal_score,
                mean_9: jit_cg.mean_9,
                worst_9: jit_cg.worst_9,
                worst_workload: jit_cg.worst_workload.clone(),
                validation_mb_per_s: (vw_val_mbs * 10.0).round() / 10.0,
                compile_latency_us: (vw_compile_us * 10.0).round() / 10.0,
                binary_or_lib_kb: vw_lib_kb,
                verified_tcb_loc: Some(tcb_loc),
            },
            EngineSummary {
                engine: "wasmi 0.45 (Unverified Rust Interpreter)".into(),
                engine_id: "wasmi".into(),
                universal_score: wasmi_cg.universal_score,
                mean_9: wasmi_cg.mean_9,
                worst_9: wasmi_cg.worst_9,
                worst_workload: wasmi_cg.worst_workload.clone(),
                validation_mb_per_s: (wasmi_val_mbs * 10.0).round() / 10.0,
                compile_latency_us: (wasmi_compile_us * 10.0).round() / 10.0,
                binary_or_lib_kb: 1850,
                verified_tcb_loc: None,
            },
            EngineSummary {
                engine: "Wasmtime 29 Winch (Unverified Baseline JIT)".into(),
                engine_id: "wasmtime_winch".into(),
                universal_score: winch_cg.universal_score,
                mean_9: winch_cg.mean_9,
                worst_9: winch_cg.worst_9,
                worst_workload: winch_cg.worst_workload.clone(),
                validation_mb_per_s: (wt_val_mbs * 10.0).round() / 10.0,
                compile_latency_us: (winch_compile_us * 10.0).round() / 10.0,
                binary_or_lib_kb: 16400,
                verified_tcb_loc: None,
            },
            EngineSummary {
                engine: "Wasmtime 29 Cranelift (Unverified Opt JIT)".into(),
                engine_id: "wasmtime_cranelift".into(),
                universal_score: clift_cg.universal_score,
                mean_9: clift_cg.mean_9,
                worst_9: clift_cg.worst_9,
                worst_workload: clift_cg.worst_workload.clone(),
                validation_mb_per_s: (wt_val_mbs * 10.0).round() / 10.0,
                compile_latency_us: (clift_compile_us * 10.0).round() / 10.0,
                binary_or_lib_kb: 16400,
                verified_tcb_loc: None,
            },
        ],
        workloads: workload_results,
    };

    let out_path = repo_root.join("benchmarks/results.json");
    fs::write(
        &out_path,
        serde_json::to_string_pretty(&report).unwrap() + "\n",
    )
    .unwrap();
    println!("Saved head-to-head 9-workload benchmark report to {}", out_path.display());
}
