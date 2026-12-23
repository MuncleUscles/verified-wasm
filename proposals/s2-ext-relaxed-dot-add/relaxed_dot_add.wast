;; Oracle lanes use second-operand bytes below 64 (the region
;; where signed and unsigned readings coincide) and an
;; accumulator far from overflow, where every permitted relaxed
;; refinement agrees with the exact sum pinned in the .antt
;; contract. Scalar lane extracts keep oracle invokes in i32 form.
(module
  (func $db (result v128)
    (i32x4.relaxed_dot_i8x16_i7x16_add_s
      (v128.const i8x16 10 30 -10 30 -128 127 100 100 -1 -1 1 2 3 4 5 6)
      (v128.const i8x16 20 40 20 30 63 63 63 63 1 1 63 63 63 63 63 63)
      (v128.const i32x4 1000 -1000 0 0)))
  (func (export "db0") (result i32) (i32x4.extract_lane 0 (call $db)))
  (func (export "db1") (result i32) (i32x4.extract_lane 1 (call $db)))
  (func (export "db2") (result i32) (i32x4.extract_lane 2 (call $db)))
  (func (export "db3") (result i32) (i32x4.extract_lane 3 (call $db))))

(assert_return (invoke "db0") (i32.const 3100))
(assert_return (invoke "db1") (i32.const 11537))
(assert_return (invoke "db2") (i32.const 187))
(assert_return (invoke "db3") (i32.const 1134))
