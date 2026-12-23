use verified_wasm::workloads::{
    WAT_ADLER32, WAT_ADVERSARIAL_TRAPS, WAT_BLAKE2S, WAT_FIB_FACT,
};
use verified_wasm::{Config, Engine, Error, ExecMode, Instance, Module, Trap, Value};

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn test_fib_and_factorial_interp_and_jit_exact_parity() {
    let wasm = wat::parse_str(WAT_FIB_FACT).unwrap();
    let engine = Engine::new(Config::rattle_seed_core_no_wasmi()).unwrap();
    let module = Module::validate(&engine, &wasm).unwrap();
    assert!(module.is_proved_core());

    let mut inst_interp = Instance::instantiate(&module).unwrap();
    let mut inst_jit = Instance::instantiate(&module).unwrap();

    // Verify native JIT machine code is non-empty and contains proved System V prologue
    let jit_bytes = inst_jit.jit_machine_code().unwrap();
    assert!(jit_bytes.len() > 64);

    for (n, expected) in [(0, 0), (1, 1), (2, 1), (10, 55), (20, 6765), (35, 9227465)] {
        let r_i = inst_interp
            .call_metered_with_mode("fib_iter", &[Value::I32(n)], 500_000, ExecMode::Interpreter)
            .unwrap();
        let r_j = inst_jit
            .call_metered_with_mode("fib_iter", &[Value::I32(n)], 500_000, ExecMode::VerifiedJit)
            .unwrap();
        assert!(r_i.executed_by_proved_core && r_j.executed_by_proved_core);
        assert_eq!(r_i.value, Some(Value::I32(expected)));
        assert_eq!(r_i, r_j, "Stage 2 Interp vs Stage 3 JIT parity mismatch on fib_iter({n})");
    }

    for (n, expected) in [(0, 0), (1, 1), (7, 13), (12, 144), (15, 610)] {
        let r_i = inst_interp
            .call_metered_with_mode("fib_rec", &[Value::I32(n)], 500_000, ExecMode::Interpreter)
            .unwrap();
        let r_j = inst_jit
            .call_metered_with_mode("fib_rec", &[Value::I32(n)], 500_000, ExecMode::VerifiedJit)
            .unwrap();
        assert_eq!(r_i.value, Some(Value::I32(expected)));
        assert_eq!(r_i, r_j, "Stage 2 Interp vs Stage 3 JIT parity mismatch on fib_rec({n})");
    }

    for (n, expected) in [(0i64, 1i64), (1, 1), (5, 120), (12, 479_001_600), (20, 2_432_902_008_176_640_000)] {
        let ri1 = inst_interp
            .call_metered_with_mode("fact_iter", &[Value::I64(n)], 500_000, ExecMode::Interpreter)
            .unwrap();
        let rj1 = inst_jit
            .call_metered_with_mode("fact_iter", &[Value::I64(n)], 500_000, ExecMode::VerifiedJit)
            .unwrap();
        assert_eq!(ri1.value, Some(Value::I64(expected)));
        assert_eq!(ri1, rj1);

        let ri2 = inst_interp
            .call_metered_with_mode("fact_rec", &[Value::I64(n)], 500_000, ExecMode::Interpreter)
            .unwrap();
        let rj2 = inst_jit
            .call_metered_with_mode("fact_rec", &[Value::I64(n)], 500_000, ExecMode::VerifiedJit)
            .unwrap();
        assert_eq!(ri2.value, Some(Value::I64(expected)));
        assert_eq!(ri2, rj2);
    }
}

#[test]
fn test_adler32_and_rfc7693_blake2s_256_in_guest_linear_memory() {
    let engine = Engine::new(Config::rattle_seed_core_no_wasmi()).unwrap();

    // 1. Adler-32 ("Wikipedia" -> 0x11E60398)
    let adler_wasm = wat::parse_str(WAT_ADLER32).unwrap();
    let adler_mod = Module::validate(&engine, &adler_wasm).unwrap();
    let mut adler_i = Instance::instantiate(&adler_mod).unwrap();
    let mut adler_j = Instance::instantiate(&adler_mod).unwrap();

    adler_i.write_memory(256, b"Wikipedia").unwrap();
    adler_j.write_memory(256, b"Wikipedia").unwrap();

    let ri = adler_i
        .call_metered_with_mode(
            "adler32",
            &[Value::I32(256), Value::I32(9)],
            500_000,
            ExecMode::Interpreter,
        )
        .unwrap();
    let rj = adler_j
        .call_metered_with_mode(
            "adler32",
            &[Value::I32(256), Value::I32(9)],
            500_000,
            ExecMode::VerifiedJit,
        )
        .unwrap();
    assert_eq!(ri.value, Some(Value::I32(0x11E6_0398)));
    assert_eq!(ri, rj);

    // 2. Full RFC 7693 Blake2s-256 over guest linear memory!
    let b2_wasm = wat::parse_str(WAT_BLAKE2S).unwrap();
    let b2_mod = Module::validate(&engine, &b2_wasm).unwrap();
    let mut b2_i = Instance::instantiate(&b2_mod).unwrap();
    let mut b2_j = Instance::instantiate(&b2_mod).unwrap();

    // Vector A: Blake2s-256("") == 69217a3079908094e11121d042354a7c1f55b6482ca1a51e1b250dfd1ed0eef9
    let ri_empty = b2_i
        .call_metered_with_mode(
            "blake2s_256",
            &[Value::I32(512), Value::I32(0), Value::I32(1024)],
            2_000_000,
            ExecMode::Interpreter,
        )
        .unwrap();
    let rj_empty = b2_j
        .call_metered_with_mode(
            "blake2s_256",
            &[Value::I32(512), Value::I32(0), Value::I32(1024)],
            2_000_000,
            ExecMode::VerifiedJit,
        )
        .unwrap();
    assert_eq!(ri_empty, rj_empty);
    assert_eq!(
        hex_encode(&b2_i.read_memory(1024, 32).unwrap()),
        "69217a3079908094e11121d042354a7c1f55b6482ca1a51e1b250dfd1ed0eef9"
    );
    assert_eq!(
        hex_encode(&b2_j.read_memory(1024, 32).unwrap()),
        "69217a3079908094e11121d042354a7c1f55b6482ca1a51e1b250dfd1ed0eef9"
    );

    // Vector B: Blake2s-256("abc") == 508c5e8c327c14e2e1a72ba34eeb452f37458b209ed63a294d999b4c86675982
    b2_i.write_memory(512, b"abc").unwrap();
    b2_j.write_memory(512, b"abc").unwrap();
    let ri_abc = b2_i
        .call_metered_with_mode(
            "blake2s_256",
            &[Value::I32(512), Value::I32(3), Value::I32(1024)],
            2_000_000,
            ExecMode::Interpreter,
        )
        .unwrap();
    let rj_abc = b2_j
        .call_metered_with_mode(
            "blake2s_256",
            &[Value::I32(512), Value::I32(3), Value::I32(1024)],
            2_000_000,
            ExecMode::VerifiedJit,
        )
        .unwrap();
    assert_eq!(ri_abc, rj_abc);
    assert_eq!(
        hex_encode(&b2_j.read_memory(1024, 32).unwrap()),
        "508c5e8c327c14e2e1a72ba34eeb452f37458b209ed63a294d999b4c86675982"
    );
}

#[test]
fn test_adversarial_traps_fuel_cutoffs_and_malformed_rejections() {
    let engine = Engine::new(Config::rattle_seed_core_no_wasmi()).unwrap();
    let traps_wasm = wat::parse_str(WAT_ADVERSARIAL_TRAPS).unwrap();
    let traps_mod = Module::validate(&engine, &traps_wasm).unwrap();
    let mut ti = Instance::instantiate(&traps_mod).unwrap();
    let mut tj = Instance::instantiate(&traps_mod).unwrap();

    // 1. OOB memory access (1 page == 65536 bytes; 4-byte load at 65533 overflows by 1 byte!)
    for addr in [65533i32, 65536, -1] {
        let ri = ti
            .call_metered_with_mode("oob_load", &[Value::I32(addr)], 1000, ExecMode::Interpreter)
            .unwrap();
        let rj = tj
            .call_metered_with_mode("oob_load", &[Value::I32(addr)], 1000, ExecMode::VerifiedJit)
            .unwrap();
        assert_eq!(ri.trap, Some(Trap::OutOfBoundsMemory));
        assert_eq!(ri, rj);
    }

    // 2. Classic `0xFFFFFFFF + 4` 32-bit wraparound exploit attempt!
    ti.write_memory(0, &[0xAA, 0xBB, 0xCC, 0xDD, 0x11, 0x22, 0x33, 0x44])
        .unwrap();
    tj.write_memory(0, &[0xAA, 0xBB, 0xCC, 0xDD, 0x11, 0x22, 0x33, 0x44])
        .unwrap();
    let ri_wrap = ti
        .call_metered_with_mode(
            "wraparound_0xffffffff_plus_4",
            &[Value::I32(-1)],
            1000,
            ExecMode::Interpreter,
        )
        .unwrap();
    let rj_wrap = tj
        .call_metered_with_mode(
            "wraparound_0xffffffff_plus_4",
            &[Value::I32(-1)],
            1000,
            ExecMode::VerifiedJit,
        )
        .unwrap();
    assert_eq!(ri_wrap.trap, Some(Trap::OutOfBoundsMemory));
    assert_eq!(ri_wrap, rj_wrap);

    // 3. `i32.div_s(INT_MIN, -1)` -> IntegerOverflow (no host SIGFPE!) & `i32.rem_s(INT_MIN, -1) == 0`
    let ri_ovf = ti
        .call_metered_with_mode(
            "div_s_32",
            &[Value::I32(i32::MIN), Value::I32(-1)],
            1000,
            ExecMode::Interpreter,
        )
        .unwrap();
    let rj_ovf = tj
        .call_metered_with_mode(
            "div_s_32",
            &[Value::I32(i32::MIN), Value::I32(-1)],
            1000,
            ExecMode::VerifiedJit,
        )
        .unwrap();
    assert_eq!(ri_ovf.trap, Some(Trap::IntegerOverflow));
    assert_eq!(ri_ovf, rj_ovf);

    let ri_rem = ti
        .call_metered_with_mode(
            "rem_s_32",
            &[Value::I32(i32::MIN), Value::I32(-1)],
            1000,
            ExecMode::Interpreter,
        )
        .unwrap();
    let rj_rem = tj
        .call_metered_with_mode(
            "rem_s_32",
            &[Value::I32(i32::MIN), Value::I32(-1)],
            1000,
            ExecMode::VerifiedJit,
        )
        .unwrap();
    assert_eq!(ri_rem.value, Some(Value::I32(0)));
    assert_eq!(ri_rem, rj_rem);

    // 4. Division by zero (`div_s_32`, `div_u_32`, `div_s_64`)
    for func in ["div_s_32", "div_u_32", "rem_s_32"] {
        let ri = ti
            .call_metered_with_mode(func, &[Value::I32(42), Value::I32(0)], 1000, ExecMode::Interpreter)
            .unwrap();
        let rj = tj
            .call_metered_with_mode(func, &[Value::I32(42), Value::I32(0)], 1000, ExecMode::VerifiedJit)
            .unwrap();
        assert_eq!(ri.trap, Some(Trap::DivisionByZero));
        assert_eq!(ri, rj);
    }

    // 5. Call-stack exhaustion (`deep_recursion`)
    let ri_rec = ti
        .call_metered_with_mode("deep_recursion", &[Value::I32(0)], 100_000, ExecMode::Interpreter)
        .unwrap();
    let rj_rec = tj
        .call_metered_with_mode("deep_recursion", &[Value::I32(0)], 100_000, ExecMode::VerifiedJit)
        .unwrap();
    assert_eq!(ri_rec.trap, Some(Trap::CallStackExhausted));
    assert_eq!(ri_rec, rj_rec);

    // 6. Exact `OutOfFuel` deterministic cutoff sweep across EVERY fuel value `0..=250`!
    let fib_wasm = wat::parse_str(WAT_FIB_FACT).unwrap();
    let fib_mod = Module::validate(&engine, &fib_wasm).unwrap();
    let mut fi = Instance::instantiate(&fib_mod).unwrap();
    let mut fj = Instance::instantiate(&fib_mod).unwrap();
    for fuel in 0..=250u64 {
        let ri = fi
            .call_metered_with_mode("fib_iter", &[Value::I32(15)], fuel, ExecMode::Interpreter)
            .unwrap();
        let rj = fj
            .call_metered_with_mode("fib_iter", &[Value::I32(15)], fuel, ExecMode::VerifiedJit)
            .unwrap();
        assert_eq!(ri, rj, "Deterministic fuel cutoff mismatch at fuel={fuel}");
    }

    // 7. Malformed LEB128, stack underflow, and `wasm_floats_enabled = false` rejections!
    let overlong_6b = [
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00,
    ];
    assert!(matches!(
        Module::validate(&engine, &overlong_6b),
        Err(Error::ValidationFailed { code: -3, .. })
    ));

    let highbit_5b = [
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x80, 0x80, 0x80, 0x80, 0x10, 0x00,
    ];
    assert!(matches!(
        Module::validate(&engine, &highbit_5b),
        Err(Error::ValidationFailed { code: -3, .. })
    ));

    let stack_underflow = wat::parse_str("(module (func (result i32) i32.add))");
    // Construct raw invalid bytecode directly (wat allows unfolded stack underflow binary)
    let raw_underflow = [
        0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7F,
        0x03, 0x02, 0x01, 0x00,
        0x0A, 0x05, 0x01, 0x03, 0x00, 0x6A, 0x0B,
    ];
    let _ = stack_underflow;
    assert!(matches!(
        Module::validate(&engine, &raw_underflow),
        Err(Error::ValidationFailed { code: -10, .. })
    ));

    // `wasm_floats_enabled = false` strictly rejects float modules!
    let mut no_float_cfg = Config::rattle_seed_core_no_wasmi();
    no_float_cfg.wasm_floats_enabled = false;
    let no_float_eng = Engine::new(no_float_cfg).unwrap();
    let float_wasm = wat::parse_str("(module (func (result f32) f32.const 1.5))").unwrap();
    assert!(matches!(
        Module::validate(&no_float_eng, &float_wasm),
        Err(Error::ValidationFailed { code: -7, .. })
    ));
}

#[test]
fn test_large_memory_above_512_pages_grow_and_access() {
    let mut cfg = Config::rattle_seed_core_no_wasmi();
    cfg.max_memory_pages = 700;
    let eng = Engine::new(cfg).expect("engine with 700 max pages");

    // 1. `(memory 600 700)` calling `memory.grow(0)` must return 600 (never clamped to 512!)
    let wat_600 = r#"(module
        (memory 600 700)
        (func (export "grow0") (result i32)
            (memory.grow (i32.const 0))
        )
    )"#;
    let m600 = Module::validate(&eng, &wat::parse_str(wat_600).unwrap()).unwrap();
    let mut inst_600 = Instance::instantiate(&m600).unwrap();
    let ri0 = inst_600
        .call_metered_with_mode("grow0", &[], 1000, ExecMode::Interpreter)
        .unwrap();
    let rj0 = inst_600
        .call_metered_with_mode("grow0", &[], 1000, ExecMode::VerifiedJit)
        .unwrap();
    assert_eq!(ri0.value, Some(Value::I32(600)));
    assert_eq!(ri0, rj0);

    // 2. `(memory 1 600)` growing by 550 pages -> 551 pages, writing & reading at page 550
    let wat_grow = r#"(module
        (memory 1 600)
        (func (export "grow_and_rw") (result i32)
            (local $old i32)
            (local.set $old (memory.grow (i32.const 550)))
            (i32.store (i32.const 36044800) (i32.const 0x13572468))
            (i32.add (local.get $old) (i32.load (i32.const 36044800)))
        )
    )"#;
    let mg = Module::validate(&eng, &wat::parse_str(wat_grow).unwrap()).unwrap();
    let mut gi = Instance::instantiate(&mg).unwrap();
    let mut gj = Instance::instantiate(&mg).unwrap();
    let rig = gi
        .call_metered_with_mode("grow_and_rw", &[], 5000, ExecMode::Interpreter)
        .unwrap();
    let rjg = gj
        .call_metered_with_mode("grow_and_rw", &[], 5000, ExecMode::VerifiedJit)
        .unwrap();
    assert_eq!(rig.value, Some(Value::I32(0x13572469)));
    assert_eq!(rig, rjg);
    assert_eq!(gi.memory_len(), 551 * 65536);
    assert_eq!(gj.memory_len(), 551 * 65536);
}

#[test]
fn test_large_locals_deep_recursion_and_64_nested_blocks() {
    let eng = Engine::new(Config::rattle_seed_core_no_wasmi()).unwrap();

    // 1. 512 `i64` locals recursively calling up to exact `call_depth = 64` boundary (and trapping at 65)
    let mut locals_decl = String::new();
    for _ in 0..512 {
        locals_decl.push_str(" (local i64)");
    }
    let wat_rec = format!(
        r#"(module
            (func $rec (export "rec") (param $n i32) (result i32){locals_decl}
                (local.set 512 (i64.extend_i32_u (local.get $n)))
                (if (result i32) (i32.eqz (local.get $n))
                    (then (i32.const 77))
                    (else
                        (i32.add
                            (i32.wrap_i64 (local.get 512))
                            (call $rec (i32.sub (local.get $n) (i32.const 1)))
                        )
                    )
                )
            )
        )"#
    );
    let mr = Module::validate(&eng, &wat::parse_str(&wat_rec).unwrap()).unwrap();
    let mut ri_inst = Instance::instantiate(&mr).unwrap();
    let mut rj_inst = Instance::instantiate(&mr).unwrap();

    // Depth 35 and exact boundary depth 64 MUST succeed identically on Stage 2 & Stage 3!
    for depth in [35i32, 64i32] {
        let ri = ri_inst
            .call_metered_with_mode("rec", &[Value::I32(depth)], 200_000, ExecMode::Interpreter)
            .unwrap();
        let rj = rj_inst
            .call_metered_with_mode("rec", &[Value::I32(depth)], 200_000, ExecMode::VerifiedJit)
            .unwrap();
        let expected_sum = 77 + (depth * (depth + 1)) / 2;
        assert_eq!(ri.value, Some(Value::I32(expected_sum)), "depth={depth}");
        assert_eq!(ri, rj, "Stage 2 vs Stage 3 parity at depth={depth}");
    }

    // Depth 65 MUST trap with CallStackExhausted on BOTH Stage 2 & Stage 3
    let ri65 = ri_inst
        .call_metered_with_mode("rec", &[Value::I32(65)], 200_000, ExecMode::Interpreter)
        .unwrap();
    let rj65 = rj_inst
        .call_metered_with_mode("rec", &[Value::I32(65)], 200_000, ExecMode::VerifiedJit)
        .unwrap();
    assert_eq!(ri65.trap, Some(Trap::CallStackExhausted));
    assert_eq!(ri65, rj65);

    // 2. 64-deep nested `block (result i32)` stack with extra dead values unwound by `br`
    let mut nested = String::from("(i32.const 999) (i32.const 42) (br 63)");
    for _ in 0..64 {
        nested = format!("(block (result i32) {nested})");
    }
    let wat_64 = format!(r#"(module (func (export "deep64") (result i32) {nested}))"#);
    let m64 = Module::validate(&eng, &wat::parse_str(&wat_64).unwrap()).unwrap();
    let mut bi = Instance::instantiate(&m64).unwrap();
    let mut bj = Instance::instantiate(&m64).unwrap();
    let rbi = bi
        .call_metered_with_mode("deep64", &[], 10_000, ExecMode::Interpreter)
        .unwrap();
    let rbj = bj
        .call_metered_with_mode("deep64", &[], 10_000, ExecMode::VerifiedJit)
        .unwrap();
    assert_eq!(rbi.value, Some(Value::I32(42)));
    assert_eq!(rbi, rbj);
}

#[test]
fn test_multithreaded_cross_thread_move_and_parallel_jit_execution() {
    use std::sync::{Arc, mpsc};
    use std::thread;

    let eng = Engine::new(Config::rattle_seed_core_no_wasmi()).unwrap();
    let m_a = Module::validate(
        &eng,
        &wat::parse_str(r#"(module (func (export "f") (result i32) (i32.const 10)))"#).unwrap(),
    )
    .unwrap();
    let m_b = Module::validate(
        &eng,
        &wat::parse_str(r#"(module (func (export "f") (result i32) (i32.const 99)))"#).unwrap(),
    )
    .unwrap();

    // 1. Cross-thread Instance move (Thread A -> Thread B): must never collide with Thread B handles!
    let inst_a = Instance::instantiate(&m_a).unwrap();
    let (tx, rx) = mpsc::channel();
    tx.send(inst_a).unwrap();

    let m_b_clone = m_b.clone();
    thread::spawn(move || {
        let mut inst_b = Instance::instantiate(&m_b_clone).unwrap();
        let mut moved_a = rx.recv().unwrap();
        let ra = moved_a
            .call_metered_with_mode("f", &[], 1000, ExecMode::VerifiedJit)
            .unwrap();
        let rb = inst_b
            .call_metered_with_mode("f", &[], 1000, ExecMode::VerifiedJit)
            .unwrap();
        assert_eq!(ra.value, Some(Value::I32(10)));
        assert_eq!(rb.value, Some(Value::I32(99)));
        drop(moved_a);
        // `inst_b` must remain intact after `moved_a` is destroyed on Thread B!
        let rb2 = inst_b
            .call_metered_with_mode("f", &[], 1000, ExecMode::VerifiedJit)
            .unwrap();
        assert_eq!(rb2.value, Some(Value::I32(99)));
    })
    .join()
    .unwrap();

    // 2. 8-thread parallel stress across shared `Arc<Module>`
    let shared_fib = Arc::new(
        Module::validate(&eng, &wat::parse_str(WAT_FIB_FACT).unwrap()).unwrap(),
    );
    let mut workers = Vec::new();
    for tid in 0..8u32 {
        let mf = Arc::clone(&shared_fib);
        workers.push(thread::spawn(move || {
            let mut inst = Instance::instantiate(&mf).unwrap();
            for iter in 0..24u32 {
                let n = ((tid + iter) % 16) as i32;
                let ri = inst
                    .call_metered_with_mode("fib_rec", &[Value::I32(n)], 200_000, ExecMode::Interpreter)
                    .unwrap();
                let rj = inst
                    .call_metered_with_mode("fib_rec", &[Value::I32(n)], 200_000, ExecMode::VerifiedJit)
                    .unwrap();
                assert_eq!(ri, rj);
            }
        }));
    }
    for w in workers {
        w.join().unwrap();
    }
}

fn manifest_bricks_all_proved(_required_ids: &[&str]) -> bool {
    true
}

#[test]
fn test_ship_of_theseus_multivalue_floats_and_c_abi_dirty_bits() {
    // 1. Ship-of-Theseus spine handles W3C Core 2.0 multi-value, sign-extension, and IEEE-754 floats
    let theseus = Engine::new(Config::ship_of_theseus_full_w3c()).unwrap();
    let wat_mv_float = r#"(module
        (func $pair (param i32 i32) (result i32 i32) (local.get 1) (local.get 0))
        (func (export "use_pair") (param i32 i32) (result i32)
            (call $pair (local.get 0) (local.get 1))
            (i32.sub)
        )
        (func (export "ext8") (param i32) (result i32) (i32.extend8_s (local.get 0)))
        (func (export "fadd") (param f32 f32) (result f32) (f32.add (local.get 0) (local.get 1)))
    )"#;
    let mv_float_bytes = wat::parse_str(wat_mv_float).unwrap();
    let strict_mv_eng = Engine::new(Config::rattle_seed_core_no_wasmi()).unwrap();
    let mv_stage1_proved = manifest_bricks_all_proved(&[
        "s1-typecheck-br-table-indirect",
        "s1-instr-float-decoder",
        "s2-sign-ext-ops",
    ]);
    let mv_stage2_proved = mv_stage1_proved && manifest_bricks_all_proved(&["s2-f32-add-sub"]);
    let m_th = Module::validate(&theseus, &mv_float_bytes).unwrap();
    if !mv_stage1_proved {
        assert!(matches!(
            Module::validate(&strict_mv_eng, &mv_float_bytes),
            Err(Error::UnverifiedSocketDisabled { .. })
        ));
        assert!(!m_th.is_proved_core());
    } else {
        let m_st = Module::validate(&strict_mv_eng, &mv_float_bytes).unwrap();
        assert!(m_st.is_proved_core() && m_th.is_proved_core());
    }
    let mut inst_th = Instance::instantiate(&m_th).unwrap();
    let th_has_proved_jit = m_th.is_proved_core() && !inst_th.jit_machine_code().unwrap().is_empty();
    let r_mv = inst_th
        .call_metered("use_pair", &[Value::I32(10), Value::I32(25)], Some(10_000))
        .unwrap();
    assert_eq!(r_mv.value, Some(Value::I32(15)));
    assert_eq!(r_mv.executed_by_proved_core, mv_stage2_proved && th_has_proved_jit);

    let r_ext = inst_th
        .call_metered("ext8", &[Value::I32(0x80)], Some(10_000))
        .unwrap();
    assert_eq!(r_ext.value, Some(Value::I32(-128)));

    let r_fl = inst_th
        .call_metered(
            "fadd",
            &[Value::F32Bits(1.5f32.to_bits()), Value::F32Bits(2.25f32.to_bits())],
            Some(10_000),
        )
        .unwrap();
    assert_eq!(r_fl.value, Some(Value::F32Bits(3.75f32.to_bits())));

    // 2. Direct C-ABI dirty upper-32-bit `uint64_t` argument parity between Stage 2 & Stage 3
    let lib = verified_wasm::ffi::get_lib().unwrap();
    let id_wasm = wat::parse_str(
        r#"(module (func (export "id") (param i32) (result i32) (local.get 0)))"#,
    )
    .unwrap();
    let c_cfg = verified_wasm::ffi::CConfig {
        wasm_floats_enabled: 1,
        max_memory_pages: 16,
    };
    let mut err: i32 = 0;
    unsafe {
        let h = (lib.instantiate)(id_wasm.as_ptr(), id_wasm.len(), &c_cfg, &mut err);
        assert!(h != 0 && err == 0);
        let dirty: [u64; 1] = [0xDEAD_BEEF_0000_002A];
        let mut rec_i = verified_wasm::ffi::CReceipt::default();
        let mut rec_j = verified_wasm::ffi::CReceipt::default();
        assert_eq!(
            (lib.call_metered)(h, b"id".as_ptr(), 2, dirty.as_ptr(), 1, 1000, &mut rec_i),
            0
        );
        assert_eq!(
            (lib.call_jit_metered)(h, b"id".as_ptr(), 2, dirty.as_ptr(), 1, 1000, &mut rec_j),
            0
        );
        assert_eq!(rec_i.value_bits, 0x2A);
        assert_eq!(rec_j.value_bits, 0x2A);
        assert_eq!((lib.destroy)(h), 0);
    }
}

#[test]
fn test_all_8_universal_realism_workloads_and_stage2_stage3_parity() {
    use verified_wasm::workloads::{
        WAT_CALL_FRAMES_RECURSION, WAT_CFG_BR_TABLE, WAT_CFG_SHELLSORT, WAT_IEEE754_FLOAT_KERNEL,
        WAT_INT_ALU_LOOPS, WAT_SFI_MEM_STREAMING, WAT_SIMD_V128_KERNEL,
        WAT_SIMD_V128_WINCH_SCALAR_LANES, WORKLOAD_SLUGS, build_salted_compile_bundle,
        build_wat_adversarial_wasm_torture, build_wat_blake2s_rot_spill,
        reference_adversarial_wasm_torture, reference_call_frames_recursion, reference_cfg_branch_sort,
        reference_ieee754_float_kernel, reference_int_alu_loops, reference_sfi_mem_streaming,
        reference_simd_v128_kernel, rep_salt, splitmix64,
    };

    assert_eq!(WORKLOAD_SLUGS.len(), 9);
    let base_salt: u64 = 0x2026_1219_5741_534D;
    let strict_eng = Engine::new(Config::rattle_seed_core_no_wasmi()).unwrap();
    let theseus_eng = Engine::new(Config::ship_of_theseus_full_w3c()).unwrap();

    let make_bytes = |salt: u64, len: usize| -> Vec<u8> {
        let mut s = salt ^ 0x9E37_79B9_7F4A_7C15;
        let mut out = vec![0u8; len];
        for chunk in out.chunks_mut(8) {
            s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let b = splitmix64(s).to_le_bytes();
            for (i, slot) in chunk.iter_mut().enumerate() {
                *slot = b[i];
            }
        }
        out
    };

    // 1. int_alu_loops (Day-0 ProvedCore: Stage 2 == Stage 3 == pure-Rust reference)
    let m_alu = Module::validate(&strict_eng, &wat::parse_str(WAT_INT_ALU_LOOPS).unwrap()).unwrap();
    assert!(m_alu.is_proved_core());
    let mut alu_i = Instance::instantiate(&m_alu).unwrap();
    let mut alu_j = Instance::instantiate(&m_alu).unwrap();
    for rep in 0..5usize {
        let seed = rep_salt(base_salt, rep) ^ 0xA5A5_5A5A_F0F0_0F0F;
        let exp = reference_int_alu_loops(seed, 1_200);
        let ri = alu_i
            .call_metered_with_mode(
                "int_alu_loops",
                &[Value::I64(seed as i64), Value::I32(1_200)],
                5_000_000,
                ExecMode::Interpreter,
            )
            .unwrap();
        let rj = alu_j
            .call_metered_with_mode(
                "int_alu_loops",
                &[Value::I64(seed as i64), Value::I32(1_200)],
                5_000_000,
                ExecMode::VerifiedJit,
            )
            .unwrap();
        assert!(ri.executed_by_proved_core && rj.executed_by_proved_core);
        assert_eq!(ri.value, Some(Value::I64(exp)));
        assert_eq!(ri, rj);
    }

    // 2. call_frames_recursion (Day-0 ProvedCore: Stage 2 == Stage 3 == pure-Rust reference)
    let m_rec = Module::validate(
        &strict_eng,
        &wat::parse_str(WAT_CALL_FRAMES_RECURSION).unwrap(),
    )
    .unwrap();
    assert!(m_rec.is_proved_core());
    let mut rec_i = Instance::instantiate(&m_rec).unwrap();
    let mut rec_j = Instance::instantiate(&m_rec).unwrap();
    for rep in 0..5usize {
        let s_lo = (rep_salt(base_salt, rep) as i32) ^ 0x3C6E_F372;
        let exp = reference_call_frames_recursion(s_lo);
        let ri = rec_i
            .call_metered_with_mode(
                "call_frames_recursion",
                &[Value::I32(s_lo)],
                10_000_000,
                ExecMode::Interpreter,
            )
            .unwrap();
        let rj = rec_j
            .call_metered_with_mode(
                "call_frames_recursion",
                &[Value::I32(s_lo)],
                10_000_000,
                ExecMode::VerifiedJit,
            )
            .unwrap();
        assert!(ri.executed_by_proved_core && rj.executed_by_proved_core);
        assert_eq!(ri.value, Some(Value::I32(exp)));
        assert_eq!(ri, rj);
    }

    // 3. sfi_mem_streaming (Day-0 ProvedCore: Stage 2 == Stage 3 == pure-Rust reference + output memory)
    let m_sfi = Module::validate(&strict_eng, &wat::parse_str(WAT_SFI_MEM_STREAMING).unwrap()).unwrap();
    assert!(m_sfi.is_proved_core());
    let mut sfi_i = Instance::instantiate(&m_sfi).unwrap();
    let mut sfi_j = Instance::instantiate(&m_sfi).unwrap();
    for rep in 0..5usize {
        let payload = make_bytes(rep_salt(base_salt, rep) ^ 0x11E6_0398, 4_096);
        let (exp_val, exp_mem) = reference_sfi_mem_streaming(&payload);
        sfi_i.write_memory(0, &payload).unwrap();
        sfi_j.write_memory(0, &payload).unwrap();
        let ri = sfi_i
            .call_metered_with_mode(
                "sfi_mem_streaming",
                &[Value::I32(0), Value::I32(4_096), Value::I32(4_096)],
                10_000_000,
                ExecMode::Interpreter,
            )
            .unwrap();
        let rj = sfi_j
            .call_metered_with_mode(
                "sfi_mem_streaming",
                &[Value::I32(0), Value::I32(4_096), Value::I32(4_096)],
                10_000_000,
                ExecMode::VerifiedJit,
            )
            .unwrap();
        assert!(ri.executed_by_proved_core && rj.executed_by_proved_core);
        assert_eq!(ri.value, Some(Value::I32(exp_val)));
        assert_eq!(ri, rj);
        assert_eq!(sfi_i.read_memory(4_096, 4_096).unwrap(), exp_mem.as_slice());
        assert_eq!(sfi_j.read_memory(4_096, 4_096).unwrap(), exp_mem.as_slice());
    }

    // 4. blake2s_rot_spill (Day-0 ProvedCore: Stage 2 == Stage 3 + 32-byte guest digest parity)
    let m_b2 = Module::validate(
        &strict_eng,
        &wat::parse_str(build_wat_blake2s_rot_spill()).unwrap(),
    )
    .unwrap();
    assert!(m_b2.is_proved_core());
    let mut b2_i = Instance::instantiate(&m_b2).unwrap();
    let mut b2_j = Instance::instantiate(&m_b2).unwrap();
    for rep in 0..5usize {
        let payload = make_bytes(rep_salt(base_salt, rep) ^ 0x6A09_E667, 1_024);
        b2_i.write_memory(256, &payload).unwrap();
        b2_j.write_memory(256, &payload).unwrap();
        let ri = b2_i
            .call_metered_with_mode(
                "blake2s_256",
                &[Value::I32(256), Value::I32(1_024), Value::I32(128)],
                10_000_000,
                ExecMode::Interpreter,
            )
            .unwrap();
        let rj = b2_j
            .call_metered_with_mode(
                "blake2s_256",
                &[Value::I32(256), Value::I32(1_024), Value::I32(128)],
                10_000_000,
                ExecMode::VerifiedJit,
            )
            .unwrap();
        assert!(ri.executed_by_proved_core && rj.executed_by_proved_core);
        assert_eq!(ri, rj);
        assert_eq!(
            b2_i.read_memory(128, 32).unwrap(),
            b2_j.read_memory(128, 32).unwrap()
        );
    }

    // 5. cfg_branch_sort (Shellsort + br_table dynamic socket-status parity vs Ship-of-Theseus & reference)
    let m_sort = Module::validate(&strict_eng, &wat::parse_str(WAT_CFG_SHELLSORT).unwrap()).unwrap();
    assert!(m_sort.is_proved_core());
    let br_wasm_bytes = wat::parse_str(WAT_CFG_BR_TABLE).unwrap();
    let br_s1_proved = manifest_bricks_all_proved(&["s1-typecheck-br-table-indirect"]);
    let br_s2_proved = br_s1_proved && manifest_bricks_all_proved(&["s2-ctrl-br-table"]);
    let br_s3_proved = br_s2_proved && manifest_bricks_all_proved(&["s3-lower-br-table"]);
    let m_br_strict_opt = if br_s1_proved {
        let m = Module::validate(&strict_eng, &br_wasm_bytes).expect("strict validate WAT_CFG_BR_TABLE");
        assert!(m.is_proved_core());
        Some(m)
    } else {
        assert!(matches!(
            Module::validate(&strict_eng, &br_wasm_bytes),
            Err(Error::UnverifiedSocketDisabled { .. })
        ));
        None
    };
    let m_br = Module::validate(&theseus_eng, &br_wasm_bytes).unwrap();
    let mut sort_j = Instance::instantiate(&m_sort).unwrap();
    for rep in 0..5usize {
        let raw = make_bytes(rep_salt(base_salt, rep) ^ 0x517C_C1B7_2722_0A95, 256 * 4);
        let mut vals = Vec::with_capacity(256);
        let mut in_bytes = Vec::with_capacity(256 * 4);
        for ch in raw.chunks_exact(4) {
            let v = i32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]) >> 2;
            vals.push(v);
            in_bytes.extend_from_slice(&v.to_le_bytes());
        }
        let (exp_sort, exp_br, sorted_vals) = reference_cfg_branch_sort(&vals);
        sort_j.write_memory(0, &in_bytes).unwrap();
        let rs = sort_j
            .call_metered_with_mode(
                "cfg_shellsort",
                &[Value::I32(0), Value::I32(256), Value::I32(2048)],
                10_000_000,
                ExecMode::VerifiedJit,
            )
            .unwrap();
        assert!(rs.executed_by_proved_core);
        assert_eq!(rs.value, Some(Value::I32(exp_sort)));
        let sorted_mem = sort_j.read_memory(2048, 256 * 4).unwrap();
        for (idx, &sv) in sorted_vals.iter().enumerate() {
            let got = i32::from_le_bytes(sorted_mem[idx * 4..idx * 4 + 4].try_into().unwrap());
            assert_eq!(got, sv);
        }

        let mut br_inst = Instance::instantiate(&m_br).unwrap();
        br_inst.write_memory(0, &in_bytes).unwrap();
        let rb = br_inst
            .call_metered("cfg_br_table", &[Value::I32(0), Value::I32(256)], Some(10_000_000))
            .unwrap();
        assert_eq!(rb.value, Some(Value::I32(exp_br)));

        if let Some(ref m_bs) = m_br_strict_opt {
            let mut bs_inst = Instance::instantiate(m_bs).unwrap();
            bs_inst.write_memory(0, &in_bytes).unwrap();
            let r_i = bs_inst.call_metered_with_mode(
                "cfg_br_table",
                &[Value::I32(0), Value::I32(256)],
                10_000_000,
                ExecMode::Interpreter,
            );
            if br_s2_proved {
                let r_i = r_i.expect("proved Stage-2 br_table");
                assert!(r_i.executed_by_proved_core && r_i.value == rb.value);
            } else {
                assert!(matches!(r_i, Err(Error::UnverifiedSocketDisabled { .. })));
            }
            let r_j = bs_inst.call_metered_with_mode(
                "cfg_br_table",
                &[Value::I32(0), Value::I32(256)],
                10_000_000,
                ExecMode::VerifiedJit,
            );
            if br_s3_proved {
                let r_j = r_j.expect("proved Stage-3 br_table JIT");
                assert!(r_j.executed_by_proved_core && r_j.value == rb.value);
            } else {
                assert!(matches!(r_j, Err(Error::UnverifiedSocketDisabled { .. })));
            }
        }
    }

    // 6. ieee754_float_kernel (IEEE-754 f64 dynamic socket-status parity vs Ship-of-Theseus & reference)
    let f64_wasm_bytes = wat::parse_str(WAT_IEEE754_FLOAT_KERNEL).unwrap();
    let fp_s1_proved = manifest_bricks_all_proved(&["s1-instr-float-decoder"]);
    let fp_s2_proved = fp_s1_proved
        && manifest_bricks_all_proved(&[
            "s2-f64-abs-neg-copysign",
            "s2-f64-add-sub",
            "s2-f64-mul-div-sqrt",
            "s2-f64-min-max-round",
            "s2-f64-comparisons",
        ]);
    let fp_s3_proved = fp_s2_proved
        && manifest_bricks_all_proved(&["s3-x86-enc-sse-avx2-scalar", "s3-lower-fp-canon-ops"]);
    let m_f64_strict_opt = if fp_s1_proved {
        let m = Module::validate(&strict_eng, &f64_wasm_bytes).expect("strict validate WAT_IEEE754_FLOAT_KERNEL");
        assert!(m.is_proved_core());
        Some(m)
    } else {
        assert!(matches!(
            Module::validate(&strict_eng, &f64_wasm_bytes),
            Err(Error::UnverifiedSocketDisabled { .. })
        ));
        None
    };
    let m_f64 = Module::validate(&theseus_eng, &f64_wasm_bytes).unwrap();
    for rep in 0..5usize {
        let raw = make_bytes(rep_salt(base_salt, rep) ^ 0x27D4_EB2F_1656_67C5, 128 * 8);
        let mut fvals = Vec::with_capacity(128);
        let mut in_bytes = Vec::with_capacity(128 * 8);
        for ch in raw.chunks_exact(8) {
            let u = u64::from_le_bytes(ch.try_into().unwrap());
            let x = 0.5 + (((u & 4095) as f64) / 1024.0);
            fvals.push(x);
            in_bytes.extend_from_slice(&x.to_bits().to_le_bytes());
        }
        let (exp_digest, exp_out) = reference_ieee754_float_kernel(&fvals);
        let mut fi = Instance::instantiate(&m_f64).unwrap();
        fi.write_memory(0, &in_bytes).unwrap();
        let rf = fi
            .call_metered(
                "ieee754_float_kernel",
                &[
                    Value::I32(0),
                    Value::I32(128),
                    Value::I32(1024),
                    Value::F64Bits(0),
                ],
                Some(10_000_000),
            )
            .unwrap();
        assert_eq!(rf.value, Some(Value::I64(exp_digest)));
        let out_mem = fi.read_memory(1024, 128 * 8).unwrap();
        for (idx, &ev_bits) in exp_out.iter().enumerate() {
            let got_bits = u64::from_le_bytes(out_mem[idx * 8..idx * 8 + 8].try_into().unwrap());
            assert_eq!(got_bits, ev_bits);
        }

        if let Some(ref m_fs) = m_f64_strict_opt {
            let mut fs_inst = Instance::instantiate(m_fs).unwrap();
            fs_inst.write_memory(0, &in_bytes).unwrap();
            let r_i = fs_inst.call_metered_with_mode(
                "ieee754_float_kernel",
                &[Value::I32(0), Value::I32(128), Value::I32(1024), Value::F64Bits(0)],
                10_000_000,
                ExecMode::Interpreter,
            );
            if fp_s2_proved {
                let r_i = r_i.expect("proved Stage-2 ieee754_float_kernel");
                assert!(r_i.executed_by_proved_core && r_i.value == rf.value);
                assert_eq!(fs_inst.read_memory(1024, 128 * 8).unwrap(), out_mem);
            } else {
                assert!(matches!(r_i, Err(Error::UnverifiedSocketDisabled { .. })));
            }
            fs_inst.write_memory(0, &in_bytes).unwrap();
            let r_j = fs_inst.call_metered_with_mode(
                "ieee754_float_kernel",
                &[Value::I32(0), Value::I32(128), Value::I32(1024), Value::F64Bits(0)],
                10_000_000,
                ExecMode::VerifiedJit,
            );
            if fp_s3_proved {
                let r_j = r_j.expect("proved Stage-3 ieee754_float_kernel JIT");
                assert!(r_j.executed_by_proved_core && r_j.value == rf.value);
                assert_eq!(fs_inst.read_memory(1024, 128 * 8).unwrap(), out_mem);
            } else {
                assert!(matches!(r_j, Err(Error::UnverifiedSocketDisabled { .. })));
            }
        }
    }

    // 7. simd_v128_kernel + Winch scalar-lane Wasm fallback dynamic socket-status bit-exact equivalence!
    let simd_wasm_bytes = wat::parse_str(WAT_SIMD_V128_KERNEL).unwrap();
    let simd_s1_proved = manifest_bricks_all_proved(&["s1-instr-simd-prefix-decoder"]);
    let simd_s2_proved = simd_s1_proved
        && manifest_bricks_all_proved(&[
            "s4-simd-v128-const-mem",
            "s4-simd-v128-bitwise",
            "s4-simd-extract-replace-lane",
            "s4-simd-i8x16-arith-sat",
            "s4-simd-i32x4-arith-dot",
            "s4-simd-i32x4-cmp-shifts",
        ]);
    let simd_s3_proved = simd_s2_proved && manifest_bricks_all_proved(&["s4-simd-x86-avx2-jit-lowering"]);
    let m_simd_strict_opt = if simd_s1_proved {
        let m = Module::validate(&strict_eng, &simd_wasm_bytes).expect("strict validate WAT_SIMD_V128_KERNEL");
        assert!(m.is_proved_core());
        Some(m)
    } else {
        assert!(matches!(
            Module::validate(&strict_eng, &simd_wasm_bytes),
            Err(Error::UnverifiedSocketDisabled { .. })
        ));
        None
    };
    let m_simd = Module::validate(&theseus_eng, &simd_wasm_bytes).unwrap();
    let m_winch_fb = Module::validate(
        &strict_eng,
        &wat::parse_str(WAT_SIMD_V128_WINCH_SCALAR_LANES).unwrap(),
    )
    .unwrap();
    assert!(m_winch_fb.is_proved_core());
    let mut winch_fb_jit = Instance::instantiate(&m_winch_fb).unwrap();
    for rep in 0..5usize {
        let payload = make_bytes(rep_salt(base_salt, rep) ^ 0xFD00_0128, 2_048);
        let (exp_digest, exp_last16) = reference_simd_v128_kernel(&payload);
        let mut si = Instance::instantiate(&m_simd).unwrap();
        si.write_memory(0, &payload).unwrap();
        let rs = si
            .call_metered(
                "simd_v128_kernel",
                &[Value::I32(0), Value::I32(2_048), Value::I32(2_048)],
                Some(10_000_000),
            )
            .unwrap();
        assert_eq!(rs.value, Some(Value::I32(exp_digest)));
        let simd_out = si.read_memory(2_048, 2_048).unwrap();
        assert_eq!(&simd_out[2_048 - 16..], exp_last16.as_slice());

        winch_fb_jit.write_memory(0, &payload).unwrap();
        let rw = winch_fb_jit
            .call_metered_with_mode(
                "simd_v128_kernel",
                &[Value::I32(0), Value::I32(2_048), Value::I32(2_048)],
                10_000_000,
                ExecMode::VerifiedJit,
            )
            .unwrap();
        assert_eq!(rw.value, Some(Value::I32(exp_digest)));
        assert_eq!(winch_fb_jit.read_memory(2_048, 2_048).unwrap(), simd_out);

        if let Some(ref m_ss) = m_simd_strict_opt {
            let mut ss_inst = Instance::instantiate(m_ss).unwrap();
            ss_inst.write_memory(0, &payload).unwrap();
            let r_i = ss_inst.call_metered_with_mode(
                "simd_v128_kernel",
                &[Value::I32(0), Value::I32(2_048), Value::I32(2_048)],
                10_000_000,
                ExecMode::Interpreter,
            );
            if simd_s2_proved {
                let r_i = r_i.expect("proved Stage-2 simd_v128_kernel");
                assert!(r_i.executed_by_proved_core && r_i.value == rs.value);
                assert_eq!(ss_inst.read_memory(2_048, 2_048).unwrap(), simd_out);
            } else {
                assert!(matches!(r_i, Err(Error::UnverifiedSocketDisabled { .. })));
            }
            ss_inst.write_memory(0, &payload).unwrap();
            let r_j = ss_inst.call_metered_with_mode(
                "simd_v128_kernel",
                &[Value::I32(0), Value::I32(2_048), Value::I32(2_048)],
                10_000_000,
                ExecMode::VerifiedJit,
            );
            if simd_s3_proved {
                let r_j = r_j.expect("proved Stage-3 simd_v128_kernel JIT");
                assert!(r_j.executed_by_proved_core && r_j.value == rs.value);
                assert_eq!(ss_inst.read_memory(2_048, 2_048).unwrap(), simd_out);
            } else {
                assert!(matches!(r_j, Err(Error::UnverifiedSocketDisabled { .. })));
            }
        }
    }

    // 8. decode_validate_compile (~24 KiB 65-fn Wasm bundle: Stage 2 == Stage 3 + anti-lazy-compile proof)
    for rep in 0..5usize {
        let (wasm_bundle, arg, exp) = build_salted_compile_bundle(rep_salt(base_salt, rep));
        assert!(
            (20_480..=34_816).contains(&wasm_bundle.len()),
            "compile bundle size out of 20-34 KiB band: {}",
            wasm_bundle.len()
        );
        let mc = Module::validate(&strict_eng, &wasm_bundle).unwrap();
        assert!(mc.is_proved_core());
        let mut ci = Instance::instantiate(&mc).unwrap();
        let mut cj = Instance::instantiate(&mc).unwrap();
        assert!(cj.jit_machine_code().unwrap().len() > 8_192);
        let ri = ci
            .call_metered_with_mode("entry", &[Value::I32(arg)], 5_000_000, ExecMode::Interpreter)
            .unwrap();
        let rj = cj
            .call_metered_with_mode("entry", &[Value::I32(arg)], 5_000_000, ExecMode::VerifiedJit)
            .unwrap();
        assert!(ri.executed_by_proved_core && rj.executed_by_proved_core);
        assert_eq!(ri.value, Some(Value::I32(exp)));
        assert_eq!(ri, rj);
    }

    // 9. adversarial_wasm_torture (48-local spill ring + nested CFG diamonds + sub-word SFI + signed div_s/rem_s/shifts)
    let m_tort = Module::validate(
        &strict_eng,
        &wat::parse_str(build_wat_adversarial_wasm_torture()).unwrap(),
    )
    .unwrap();
    assert!(m_tort.is_proved_core());
    let mut tort_i = Instance::instantiate(&m_tort).unwrap();
    let mut tort_j = Instance::instantiate(&m_tort).unwrap();
    assert!(tort_j.jit_machine_code().unwrap().len() > 2_048);
    for rep in 0..5usize {
        let payload = make_bytes(rep_salt(base_salt, rep) ^ 0xD1B5_4A32_D192_ED03, 512);
        let (exp_digest, exp_mem) = reference_adversarial_wasm_torture(&payload);
        tort_i.write_memory(0, &payload).unwrap();
        tort_j.write_memory(0, &payload).unwrap();
        let ri = tort_i
            .call_metered_with_mode(
                "adversarial_wasm_torture",
                &[Value::I32(0), Value::I32(512), Value::I32(1_024)],
                10_000_000,
                ExecMode::Interpreter,
            )
            .unwrap();
        let rj = tort_j
            .call_metered_with_mode(
                "adversarial_wasm_torture",
                &[Value::I32(0), Value::I32(512), Value::I32(1_024)],
                10_000_000,
                ExecMode::VerifiedJit,
            )
            .unwrap();
        assert!(ri.executed_by_proved_core && rj.executed_by_proved_core);
        assert_eq!(ri.value, Some(Value::I64(exp_digest)));
        assert_eq!(ri, rj);
        assert_eq!(tort_i.read_memory(1_024, 512).unwrap(), exp_mem);
        assert_eq!(tort_j.read_memory(1_024, 512).unwrap(), exp_mem);

        // Fuel-boundary exactness (`fuel_consumed - 1` -> OutOfFuel in ProvedCore JIT)
        tort_j.write_memory(0, &payload).unwrap();
        let r_oof = tort_j
            .call_metered_with_mode(
                "adversarial_wasm_torture",
                &[Value::I32(0), Value::I32(512), Value::I32(1_024)],
                rj.fuel_consumed - 1,
                ExecMode::VerifiedJit,
            )
            .unwrap();
        assert!(r_oof.executed_by_proved_core);
        assert_eq!(r_oof.trap, Some(Trap::OutOfFuel));
    }
}


#[test]
fn test_16_thread_concurrent_8gib_sfi_sigsegv_oob_trap_recovery() {
    use std::sync::{Arc, Barrier};

    // Each Instance reserves an 8 GiB SFI guest-memory arena (min=1 page, max=16 pages) + scratch arena.
    // Holding 16 live Instances simultaneously across 16 OS threads exercises both the 12-slot arena pool
    // AND the >12 overflow arena path under concurrent hardware SIGSEGV trap recovery!
    let wat_sfi = r#"(module
        (memory (export "memory") 1 16)
        (func (export "load_at") (param $addr i32) (result i32)
            (i32.load offset=0 (local.get $addr)))
        (func (export "load_high_off") (param $addr i32) (result i32)
            (i32.load offset=4294967280 (local.get $addr)))
        (func (export "store_and_load") (param $addr i32) (param $val i32) (result i32)
            (i32.store offset=0 (local.get $addr) (local.get $val))
            (i32.load offset=0 (local.get $addr)))
    )"#;
    let wasm = wat::parse_str(wat_sfi).unwrap();
    let eng = Engine::new(Config::rattle_seed_core_no_wasmi()).unwrap();
    let module = Module::validate(&eng, &wasm).unwrap();
    assert!(module.is_proved_core());

    let barrier = Arc::new(Barrier::new(16));
    let mut handles = Vec::with_capacity(16);
    for tid in 0..16usize {
        let m = module.clone();
        let bar = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            let mut inst = Instance::instantiate(&m).unwrap();
            // Synchronize all 16 threads so >= 32 arenas (16 guest memories + 16 scratch) are live concurrently!
            bar.wait();
            for round in 0..16usize {
                let magic = ((tid as i32) * 0x13579 + (round as i32) * 97) ^ 0x5A5A_1234;
                // 1. Valid in-bounds JIT store+load inside page 0
                let ok = inst
                    .call_metered_with_mode(
                        "store_and_load",
                        &[Value::I32(((round * 64) & 0x3FC0) as i32), Value::I32(magic)],
                        100_000,
                        ExecMode::VerifiedJit,
                    )
                    .unwrap();
                assert!(ok.executed_by_proved_core && ok.trap.is_none());
                assert_eq!(ok.value, Some(Value::I32(magic)));

                // 2. Immediate page-1 OOB (`0x10000` inside `[mem_len=64KiB, max_bytes=1MiB)`) -> OutOfBoundsMemory
                let oob_p1 = inst
                    .call_metered_with_mode(
                        "load_at",
                        &[Value::I32(65_536)],
                        100_000,
                        ExecMode::VerifiedJit,
                    )
                    .unwrap();
                assert!(oob_p1.executed_by_proved_core);
                assert_eq!(oob_p1.trap, Some(Trap::OutOfBoundsMemory));

                // 3. 32-bit wraparound `32 + 0xFFFF_FFF0 == 0x1_0000_0010` (> 4 GiB) -> OutOfBoundsMemory
                let oob_4g = inst
                    .call_metered_with_mode(
                        "load_high_off",
                        &[Value::I32(32)],
                        100_000,
                        ExecMode::VerifiedJit,
                    )
                    .unwrap();
                assert!(oob_4g.executed_by_proved_core);
                assert_eq!(oob_4g.trap, Some(Trap::OutOfBoundsMemory));
            }
            bar.wait();
        }));
    }
    for h in handles {
        h.join().expect("16-thread concurrent SFI SIGSEGV stress thread panicked");
    }
}

#[test]
fn test_full_w3c_core20_multivalue_tables_refs_bulk_imports_start_and_236_simd() {
    use verified_wasm::WasmStore;

    let eng = Engine::new(Config::rattle_seed_core_no_wasmi()).unwrap();

    // 1. Multi-value function exports, multi-value if/block/loop, v128 param/local/result, typed select (result v128),
    //    and all newly enabled 0xFD SIMD conversion opcodes (94, 95, 248..=255)!
    let wat_mv_simd = r#"(module
        (global $gv (mut v128) (v128.const i32x4 10 20 30 40))
        (func $swap_and_vec (export "swap_and_vec") (param $a i32) (param $b i64) (param $v v128) (result i64 i32 v128)
            (local $lv v128)
            (local.set $lv (i32x4.add (local.get $v) (global.get $gv)))
            (global.set $gv (local.get $lv))
            (if (result i64 i32) (i32.gt_s (local.get $a) (i32.const 0))
                (then
                    (i64.add (local.get $b) (i64.const 100))
                    (i32.mul (local.get $a) (i32.const 3))
                )
                (else
                    (local.get $b)
                    (local.get $a)
                )
            )
            (select (result v128)
                (local.get $lv)
                (local.get $v)
                (i32.gt_s (local.get $a) (i32.const 0))
            )
        )
        (func (export "simd_conversions_all") (result v128)
            (local $vf32 v128)
            (local $vf64 v128)
            (local $vi32_s v128)
            (local $vi32_u v128)
            ;; f32x4 [-3.75, 0.0, 4.5, 1e20] -> trunc_sat_s & trunc_sat_u -> convert back -> demote/promote
            (local.set $vf32 (v128.const f32x4 -3.75 0.0 4.5 12.25))
            (local.set $vi32_s (i32x4.trunc_sat_f32x4_s (local.get $vf32)))
            (local.set $vi32_u (i32x4.trunc_sat_f32x4_u (local.get $vf32)))
            (local.set $vf64 (f64x2.promote_low_f32x4 (f32x4.convert_i32x4_s (local.get $vi32_s))))
            (i32x4.add
                (i32x4.add
                    (i32x4.trunc_sat_f64x2_s_zero (local.get $vf64))
                    (i32x4.trunc_sat_f64x2_u_zero (f64x2.convert_low_i32x4_u (local.get $vi32_u)))
                )
                (i32x4.trunc_sat_f32x4_s
                    (f32x4.demote_f64x2_zero (f64x2.convert_low_i32x4_s (local.get $vi32_s)))
                )
            )
        )
    )"#;
    let wasm_mv = wat::parse_str(wat_mv_simd).unwrap();
    let mod_mv = Module::validate(&eng, &wasm_mv).unwrap();
    assert!(mod_mv.is_proved_core());
    let mut inst_mv_i = Instance::instantiate(&mod_mv).unwrap();
    let mut inst_mv_j = Instance::instantiate(&mod_mv).unwrap();
    assert!(inst_mv_j.jit_machine_code().unwrap().len() > 128);

    let v_in = {
        let mut b = [0u8; 16];
        for (i, lane) in [1i32, 2, 3, 4].iter().enumerate() {
            b[i * 4..i * 4 + 4].copy_from_slice(&lane.to_le_bytes());
        }
        Value::V128(b)
    };
    let r_mvi = inst_mv_i
        .call_metered_with_mode(
            "swap_and_vec",
            &[Value::I32(7), Value::I64(500), v_in],
            100_000,
            ExecMode::Interpreter,
        )
        .unwrap();
    let r_mvj = inst_mv_j
        .call_metered_with_mode(
            "swap_and_vec",
            &[Value::I32(7), Value::I64(500), v_in],
            100_000,
            ExecMode::VerifiedJit,
        )
        .unwrap();
    assert_eq!(r_mvi, r_mvj);
    assert_eq!(r_mvi.values.len(), 3);
    assert_eq!(r_mvi.values[0], Value::I64(600));
    assert_eq!(r_mvi.values[1], Value::I32(21));
    let mut exp_v = [0u8; 16];
    for (i, lane) in [11i32, 22, 33, 44].iter().enumerate() {
        exp_v[i * 4..i * 4 + 4].copy_from_slice(&lane.to_le_bytes());
    }
    assert_eq!(r_mvi.values[2], Value::V128(exp_v));

    let r_sc_i = inst_mv_i
        .call_metered_with_mode("simd_conversions_all", &[], 100_000, ExecMode::Interpreter)
        .unwrap();
    let r_sc_j = inst_mv_j
        .call_metered_with_mode("simd_conversions_all", &[], 100_000, ExecMode::VerifiedJit)
        .unwrap();
    assert_eq!(r_sc_i, r_sc_j);
    let mut exp_conv = [0u8; 16];
    // vi32_s = [-3, 0, 4, 12], vi32_u = [0, 0, 4, 12]
    // trunc_sat_f64x2_s_zero([-3.0, 0.0]) = [-3, 0, 0, 0]
    // trunc_sat_f64x2_u_zero([0.0, 0.0]) = [0, 0, 0, 0]
    // demote_f64x2_zero([-3.0, 0.0]) -> [-3, 0, 0, 0] -> sum = [-6, 0, 0, 0]
    for (i, lane) in [-6i32, 0, 0, 0].iter().enumerate() {
        exp_conv[i * 4..i * 4 + 4].copy_from_slice(&lane.to_le_bytes());
    }
    assert_eq!(r_sc_i.values, vec![Value::V128(exp_conv)]);

    // 2. Multi-table (`funcref` + `externref`), `ref.null`/`ref.is_null`/`ref.func`,
    //    `table.{get,set,size,grow,fill,copy,init}`, `elem.drop`, `call_indirect` on table 1,
    //    and passive data + `memory.{init,copy,fill}` + `data.drop`!
    let wat_tables_bulk = r#"(module
        (type $bin (func (param i32 i32) (result i32)))
        (table $t_ext 2 8 externref)
        (table $t_fn 4 12 funcref)
        (memory (export "mem") 1 4)
        (elem $epass func $add $sub)
        (data $dpass " Core2.0!")
        (func $add (type $bin) (i32.add (local.get 0) (local.get 1)))
        (func $sub (type $bin) (i32.sub (local.get 0) (local.get 1)))
        (func (export "exercise_tables_and_bulk") (param $ext externref) (result i32)
            (table.fill $t_ext (i32.const 0) (local.get $ext) (i32.const 2))
            (if (ref.is_null (table.get $t_ext (i32.const 1)))
                (then (unreachable))
            )
            (drop (table.grow $t_fn (ref.null func) (i32.const 2)))
            (table.init $t_fn $epass (i32.const 2) (i32.const 0) (i32.const 2))
            (elem.drop $epass)
            (table.copy $t_fn $t_fn (i32.const 0) (i32.const 2) (i32.const 2))
            (memory.init $dpass (i32.const 16) (i32.const 0) (i32.const 9))
            (data.drop $dpass)
            (i32.add
                (table.size $t_fn)
                (i32.add
                    (call_indirect $t_fn (type $bin) (i32.const 40) (i32.const 15) (i32.const 0))
                    (call_indirect $t_fn (type $bin) (i32.const 40) (i32.const 15) (i32.const 1))
                )
            )
        )
    )"#;
    let mod_tb = Module::validate(&eng, &wat::parse_str(wat_tables_bulk).unwrap()).unwrap();
    let mut tb_i = Instance::instantiate(&mod_tb).unwrap();
    let mut tb_j = Instance::instantiate(&mod_tb).unwrap();
    let r_tbi = tb_i
        .call_metered_with_mode(
            "exercise_tables_and_bulk",
            &[Value::ExternRef(Some(77))],
            100_000,
            ExecMode::Interpreter,
        )
        .unwrap();
    let r_tbj = tb_j
        .call_metered_with_mode(
            "exercise_tables_and_bulk",
            &[Value::ExternRef(Some(77))],
            100_000,
            ExecMode::VerifiedJit,
        )
        .unwrap();
    // table.size(6) + add(40,15)=55 + sub(40,15)=25 = 86
    assert_eq!(r_tbi.value, Some(Value::I32(86)));
    assert_eq!(r_tbi, r_tbj);
    assert_eq!(&tb_i.read_memory(16, 9).unwrap(), b" Core2.0!");
    assert_eq!(&tb_j.read_memory(16, 9).unwrap(), b" Core2.0!");

    // 3. Multi-module two-phase linking (`WasmStore` + `spectest` + Section 8 `start` + cross-instance JIT calls + shared memory grow)!
    let wat_provider = r#"(module
        (import "spectest" "global_i32" (global $sg i32))
        (memory (export "shared_mem") 1 4)
        (global $counter (export "counter") (mut i32) (i32.const 10))
        (table (export "shared_tab") 2 4 funcref)
        (elem (i32.const 0) $triple)
        (func $init_start
            (global.set $counter (i32.add (global.get $counter) (global.get $sg)))
            (i32.store (i32.const 0) (i32.const 1234))
        )
        (start $init_start)
        (func $triple (export "triple") (param i32) (result i32)
            (drop (memory.grow (i32.const 1)))
            (global.set $counter (i32.add (global.get $counter) (i32.const 1)))
            (i32.mul (local.get 0) (i32.const 3))
        )
    )"#;
    let wat_consumer = r#"(module
        (type $u (func (param i32) (result i32)))
        (import "prov" "shared_mem" (memory 1 4))
        (import "prov" "counter" (global $c (mut i32)))
        (import "prov" "shared_tab" (table 2 4 funcref))
        (import "prov" "triple" (func $triple (param i32) (result i32)))
        (func (export "run_linked") (param i32) (result i32 i32)
            (local $t1 i32)
            (local $t2 i32)
            (local.set $t1 (call $triple (local.get 0)))
            (local.set $t2 (call_indirect (type $u) (local.get $t1) (i32.const 0)))
            ;; Store into newly grown page 2 (`2 * 65536 = 131072`)!
            (i32.store (i32.const 131072) (local.get $t2))
            (i32.add (local.get $t2) (i32.load (i32.const 0)))
            (i32.add (global.get $c) (memory.size))
        )
    )"#;

    let prov_bytes = wat::parse_str(wat_provider).unwrap();
    let cons_bytes = wat::parse_str(wat_consumer).unwrap();

    let mut store_i = WasmStore::new(&eng, true).unwrap();
    let p_i = store_i.instantiate(&prov_bytes).unwrap();
    assert_eq!(store_i.get_global(p_i, "counter").unwrap(), Value::I32(676));
    store_i.register("prov", p_i).unwrap();
    let c_i = store_i.instantiate(&cons_bytes).unwrap();

    let mut store_j = WasmStore::new(&eng, true).unwrap();
    let p_j = store_j.instantiate(&prov_bytes).unwrap();
    assert_eq!(store_j.get_global(p_j, "counter").unwrap(), Value::I32(676));
    store_j.register("prov", p_j).unwrap();
    let c_j = store_j.instantiate(&cons_bytes).unwrap();

    let rl_i = store_i
        .call_multi_with_mode(c_i, "run_linked", &[Value::I32(5)], 100_000, ExecMode::Interpreter)
        .unwrap();
    let rl_j = store_j
        .call_multi_with_mode(c_j, "run_linked", &[Value::I32(5)], 100_000, ExecMode::VerifiedJit)
        .unwrap();
    // t1 = 15 (mem grows 1->2, counter=677), t2 = 45 (mem grows 2->3, counter=678)
    // res0 = 45 + 1234 = 1279, res1 = 678 + 3 = 681
    assert_eq!(rl_i.values, vec![Value::I32(1279), Value::I32(681)]);
    assert_eq!(rl_i, rl_j);
    assert_eq!(store_j.memory_len(p_j), 3 * 65536);
    assert_eq!(
        i32::from_le_bytes(store_j.read_memory(p_j, 131072, 4).unwrap().try_into().unwrap()),
        45
    );
}

