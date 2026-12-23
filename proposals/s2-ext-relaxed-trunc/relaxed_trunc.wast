;; In-range lanes only: every permitted relaxed choice agrees here.
(module
  (func (export "s0") (result i32)
    (i32x4.extract_lane 0
      (i32x4.relaxed_trunc_f32x4_s (v128.const f32x4 1.5 -1.5 100.25 -0.5))))
  (func (export "s1") (result i32)
    (i32x4.extract_lane 1
      (i32x4.relaxed_trunc_f32x4_s (v128.const f32x4 1.5 -1.5 100.25 -0.5))))
  (func (export "s2") (result i32)
    (i32x4.extract_lane 2
      (i32x4.relaxed_trunc_f32x4_s (v128.const f32x4 1.5 -1.5 100.25 -0.5))))
  (func (export "s3") (result i32)
    (i32x4.extract_lane 3
      (i32x4.relaxed_trunc_f32x4_s (v128.const f32x4 1.5 -1.5 100.25 -0.5))))
  (func (export "u0") (result i32)
    (i32x4.extract_lane 0
      (i32x4.relaxed_trunc_f32x4_u (v128.const f32x4 1.5 2147483648.0 100.25 0.5))))
  (func (export "u1") (result i32)
    (i32x4.extract_lane 1
      (i32x4.relaxed_trunc_f32x4_u (v128.const f32x4 1.5 2147483648.0 100.25 0.5))))
  (func (export "u2") (result i32)
    (i32x4.extract_lane 2
      (i32x4.relaxed_trunc_f32x4_u (v128.const f32x4 1.5 2147483648.0 100.25 0.5))))
  (func (export "u3") (result i32)
    (i32x4.extract_lane 3
      (i32x4.relaxed_trunc_f32x4_u (v128.const f32x4 1.5 2147483648.0 100.25 0.5)))))

(assert_return (invoke "s0") (i32.const 1))
(assert_return (invoke "s1") (i32.const -1))
(assert_return (invoke "s2") (i32.const 100))
(assert_return (invoke "s3") (i32.const 0))
(assert_return (invoke "u0") (i32.const 1))
(assert_return (invoke "u1") (i32.const -2147483648))
(assert_return (invoke "u2") (i32.const 100))
(assert_return (invoke "u3") (i32.const 0))
