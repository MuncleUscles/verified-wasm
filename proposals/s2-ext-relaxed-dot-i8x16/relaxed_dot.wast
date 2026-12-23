;; i7x16 operand lanes kept inside -64..63, where every permitted
;; relaxed choice agrees with the exact signed dot product.
(module
  (func (export "d0") (result i32)
    (i32x4.extract_lane 0
      (i32x4.relaxed_dot_i8x16_i7x16_add_s
        (v128.const i8x16 1 2 3 4 -1 0 0 0 10 -10 10 -10 63 -64 63 -64)
        (v128.const i8x16 5 6 7 8 2 0 0 0 3 3 3 3 2 2 2 2)
        (v128.const i32x4 0 0 0 0))))
  (func (export "d1") (result i32)
    (i32x4.extract_lane 1
      (i32x4.relaxed_dot_i8x16_i7x16_add_s
        (v128.const i8x16 1 2 3 4 -1 0 0 0 10 -10 10 -10 63 -64 63 -64)
        (v128.const i8x16 5 6 7 8 2 0 0 0 3 3 3 3 2 2 2 2)
        (v128.const i32x4 0 0 0 0))))
  (func (export "d2") (result i32)
    (i32x4.extract_lane 2
      (i32x4.relaxed_dot_i8x16_i7x16_add_s
        (v128.const i8x16 1 2 3 4 -1 0 0 0 10 -10 10 -10 63 -64 63 -64)
        (v128.const i8x16 5 6 7 8 2 0 0 0 3 3 3 3 2 2 2 2)
        (v128.const i32x4 0 0 0 0))))
  (func (export "d3") (result i32)
    (i32x4.extract_lane 3
      (i32x4.relaxed_dot_i8x16_i7x16_add_s
        (v128.const i8x16 1 2 3 4 -1 0 0 0 10 -10 10 -10 63 -64 63 -64)
        (v128.const i8x16 5 6 7 8 2 0 0 0 3 3 3 3 2 2 2 2)
        (v128.const i32x4 0 0 0 0))))
  (func (export "a0") (result i32)
    (i32x4.extract_lane 0
      (i32x4.relaxed_dot_i8x16_i7x16_add_s
        (v128.const i8x16 1 2 3 4 0 0 0 0 0 0 0 0 0 0 0 0)
        (v128.const i8x16 5 6 7 8 0 0 0 0 0 0 0 0 0 0 0 0)
        (v128.const i32x4 1000 0 0 0)))))

(assert_return (invoke "d0") (i32.const 70))
(assert_return (invoke "d1") (i32.const -2))
(assert_return (invoke "d2") (i32.const 0))
(assert_return (invoke "d3") (i32.const -4))
(assert_return (invoke "a0") (i32.const 1070))
