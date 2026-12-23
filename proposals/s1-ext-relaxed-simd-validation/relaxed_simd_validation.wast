;; Stage-1 relaxed-simd validation probe: binary, ternary and
;; unary v128 stack shapes, mistyped/short-stack rejects.
;; Deterministic faces only. Scalar lane extracts keep the
;; oracle invoke arguments in i32/i64 form.
(module
  (func (export "swizzle0") (result i32)
    (i8x16.extract_lane_u 0
      (i8x16.relaxed_swizzle
        (v128.const i8x16 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15)
        (v128.const i8x16 15 14 13 12 11 10 9 8 7 6 5 4 3 2 1 0))))
  (func (export "swizzle15") (result i32)
    (i8x16.extract_lane_u 15
      (i8x16.relaxed_swizzle
        (v128.const i8x16 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25)
        (v128.const i8x16 3 3 3 3 3 3 3 3 3 3 3 3 3 3 3 3))))
  (func (export "rmin1") (result f32)
    (f32x4.extract_lane 1
      (f32x4.relaxed_min
        (v128.const f32x4 1.5 -2.5 0.0 7.25)
        (v128.const f32x4 -0.5 3.5 -1.0 7.0))))
  (func (export "rmax3") (result f32)
    (f32x4.extract_lane 3
      (f32x4.relaxed_max
        (v128.const f32x4 1.5 -2.5 0.0 7.25)
        (v128.const f32x4 -0.5 3.5 -1.0 7.0))))
  (func (export "madd0") (result f32)
    (f32x4.extract_lane 0
      (f32x4.relaxed_madd
        (v128.const f32x4 2.0 0.5 -1.5 4.0)
        (v128.const f32x4 3.0 -4.0 2.0 0.25)
        (v128.const f32x4 4.0 1.0 0.5 -1.0))))
  (func (export "madd2") (result f32)
    (f32x4.extract_lane 2
      (f32x4.relaxed_madd
        (v128.const f32x4 2.0 0.5 -1.5 4.0)
        (v128.const f32x4 3.0 -4.0 2.0 0.25)
        (v128.const f32x4 4.0 1.0 0.5 -1.0))))
  (func (export "laneselect1") (result i32)
    (i32x4.extract_lane 1
      (i32x4.relaxed_laneselect
        (v128.const i32x4 1 2 3 4)
        (v128.const i32x4 10 20 30 40)
        (v128.const i32x4 -1 0 -1 0))))
  (func (export "laneselect2") (result i32)
    (i32x4.extract_lane 2
      (i32x4.relaxed_laneselect
        (v128.const i32x4 1 2 3 4)
        (v128.const i32x4 10 20 30 40)
        (v128.const i32x4 -1 0 -1 0))))
  (func (export "trunc2") (result i32)
    (i32x4.extract_lane 2
      (i32x4.relaxed_trunc_f32x4_s
        (v128.const f32x4 1.5 -1.5 100.25 -0.5))))
  (func (export "trunc1") (result i32)
    (i32x4.extract_lane 1
      (i32x4.relaxed_trunc_f32x4_s
        (v128.const f32x4 1.5 -1.5 100.25 -0.5)))))

(assert_return (invoke "swizzle0") (i32.const 15))
(assert_return (invoke "swizzle15") (i32.const 13))
(assert_return (invoke "rmin1") (f32.const -2.5))
(assert_return (invoke "rmax3") (f32.const 7.25))
(assert_return (invoke "madd0") (f32.const 10.0))
(assert_return (invoke "madd2") (f32.const -2.5))
(assert_return (invoke "laneselect1") (i32.const 20))
(assert_return (invoke "laneselect2") (i32.const 3))
(assert_return (invoke "trunc2") (i32.const 100))
(assert_return (invoke "trunc1") (i32.const -1))

(assert_invalid
  (module
    (func (param v128 i64) (result v128)
      local.get 0 local.get 1 i8x16.relaxed_swizzle))
  "type mismatch")
(assert_invalid
  (module
    (func (param v128 v128) (result v128)
      local.get 0 local.get 1 f32x4.relaxed_madd))
  "type mismatch")
(assert_invalid
  (module
    (func (param i32) (result v128)
      local.get 0 i32x4.relaxed_trunc_f32x4_s))
  "type mismatch")
