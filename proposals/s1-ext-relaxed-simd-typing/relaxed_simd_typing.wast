;; Relaxed SIMD typing probe. Rejected by strict Core-2.0
;; wasmtime; accepted with only relaxed-simd enabled.
(module
  (memory 1)
  (func (export "sel") (result i32)
    (i32x4.extract_lane 0
      (i8x16.relaxed_laneselect
        (v128.const i32x4 1 2 3 4)
        (v128.const i32x4 5 6 7 8)
        (v128.const i32x4 -1 0 -1 0))))
  (func (export "trunc") (result i32)
    (i32x4.extract_lane 1
      (i32x4.relaxed_trunc_f32x4_s
        (v128.const f32x4 1.5 2.5 3.5 4.5)))))
(assert_return (invoke "sel") (i32.const 1))
(assert_return (invoke "trunc") (i32.const 2))
(assert_invalid
  (module (func (param v128) (result v128)
    (f32x4.relaxed_min (local.get 0))))
  "type mismatch: expected v128")
