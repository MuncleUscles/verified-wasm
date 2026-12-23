;; Composition of two i8x16.relaxed_swizzle operations, with
;; in-range indices only: every index byte below is below 16,
;; so all implementations the relaxed-simd proposal allows
;; agree on these results. The deterministic zeroing when
;; either stage index is out of range is committed in the
;; contract and deliberately not asserted here. The composed
;; pair also equals a single swizzle by the composed index
;; vector, which the second export checks directly. Operands
;; pass as low/high i64 halves (lane 0 is the low byte); the
;; last scalar selects the observed half of the result.
;; Strict Core 2.0 rejects i8x16.relaxed_swizzle; the
;; relaxed-simd proposal alone accepts this module.
(module
  (func $pair (param $low i64) (param $high i64) (result v128)
    (i64x2.replace_lane 1 (i64x2.splat (local.get $low))
      (local.get $high)))
  (func (export "compose")
      (param i64 i64 i64 i64 i64 i64 i32) (result i64)
    (local $chosen v128)
    (local.set $chosen
      (i8x16.relaxed_swizzle
        (i8x16.relaxed_swizzle
          (call $pair (local.get 0) (local.get 1))
          (call $pair (local.get 2) (local.get 3)))
        (call $pair (local.get 4) (local.get 5))))
    (select (i64x2.extract_lane 1 (local.get $chosen))
            (i64x2.extract_lane 0 (local.get $chosen))
            (local.get 6)))
  (func (export "single")
      (param i64 i64 i64 i64 i32) (result i64)
    (local $chosen v128)
    (local.set $chosen
      (i8x16.relaxed_swizzle
        (call $pair (local.get 0) (local.get 1))
        (call $pair (local.get 2) (local.get 3))))
    (select (i64x2.extract_lane 1 (local.get $chosen))
            (i64x2.extract_lane 0 (local.get $chosen))
            (local.get 4))))
;; a = 10..25, inner idx reverses each block of four, outer
;; jdx transposes the 4x4 byte matrix
(assert_return (invoke "compose"
  (i64.const 0x11100f0e0d0c0b0a) (i64.const 0x1918171615141312)
  (i64.const 0x0405060700010203) (i64.const 0x0c0d0e0f08090a0b)
  (i64.const 0x0d0905010c080400) (i64.const 0x0f0b07030e0a0602)
  (i32.const 0)) (i64.const 0x1814100c1915110d))
(assert_return (invoke "compose"
  (i64.const 0x11100f0e0d0c0b0a) (i64.const 0x1918171615141312)
  (i64.const 0x0405060700010203) (i64.const 0x0c0d0e0f08090a0b)
  (i64.const 0x0d0905010c080400) (i64.const 0x0f0b07030e0a0602)
  (i32.const 1)) (i64.const 0x16120e0a17130f0b))
;; the same result from one swizzle by the composed index
;; vector c where c[i] = idx[jdx[i]]
(assert_return (invoke "single"
  (i64.const 0x11100f0e0d0c0b0a) (i64.const 0x1918171615141312)
  (i64.const 0x0e0a06020f0b0703) (i64.const 0x0c0804000d090501)
  (i32.const 0)) (i64.const 0x1814100c1915110d))
(assert_return (invoke "single"
  (i64.const 0x11100f0e0d0c0b0a) (i64.const 0x1918171615141312)
  (i64.const 0x0e0a06020f0b0703) (i64.const 0x0c0804000d090501)
  (i32.const 1)) (i64.const 0x16120e0a17130f0b))
;; identity outer index leaves the inner swizzle unchanged
(assert_return (invoke "compose"
  (i64.const 0x11100f0e0d0c0b0a) (i64.const 0x1918171615141312)
  (i64.const 0x0405060700010203) (i64.const 0x0c0d0e0f08090a0b)
  (i64.const 0x0706050403020100) (i64.const 0x0f0e0d0c0b0a0908)
  (i32.const 0)) (i64.const 0x0e0f10110a0b0c0d))
(assert_return (invoke "compose"
  (i64.const 0x11100f0e0d0c0b0a) (i64.const 0x1918171615141312)
  (i64.const 0x0405060700010203) (i64.const 0x0c0d0e0f08090a0b)
  (i64.const 0x0706050403020100) (i64.const 0x0f0e0d0c0b0a0908)
  (i32.const 1)) (i64.const 0x1617181912131415))
;; identity inner index leaves the outer swizzle unchanged
(assert_return (invoke "compose"
  (i64.const 0x11100f0e0d0c0b0a) (i64.const 0x1918171615141312)
  (i64.const 0x0706050403020100) (i64.const 0x0f0e0d0c0b0a0908)
  (i64.const 0x08090a0b0c0d0e0f) (i64.const 0x0001020304050607)
  (i32.const 0)) (i64.const 0x1213141516171819))
(assert_return (invoke "compose"
  (i64.const 0x11100f0e0d0c0b0a) (i64.const 0x1918171615141312)
  (i64.const 0x0706050403020100) (i64.const 0x0f0e0d0c0b0a0908)
  (i64.const 0x08090a0b0c0d0e0f) (i64.const 0x0001020304050607)
  (i32.const 1)) (i64.const 0x0a0b0c0d0e0f1011))
;; broadcast through both stages: every byte is a[5] = 15
(assert_return (invoke "compose"
  (i64.const 0x11100f0e0d0c0b0a) (i64.const 0x1918171615141312)
  (i64.const 0x0505050505050505) (i64.const 0x0505050505050505)
  (i64.const 0x0000000000000000) (i64.const 0x0000000000000000)
  (i32.const 0)) (i64.const 0x0f0f0f0f0f0f0f0f))
(assert_return (invoke "compose"
  (i64.const 0x11100f0e0d0c0b0a) (i64.const 0x1918171615141312)
  (i64.const 0x0505050505050505) (i64.const 0x0505050505050505)
  (i64.const 0x0000000000000000) (i64.const 0x0000000000000000)
  (i32.const 1)) (i64.const 0x0f0f0f0f0f0f0f0f))
;; rotate composed with rotate is rotate by two
(assert_return (invoke "compose"
  (i64.const 0x0706050403020100) (i64.const 0x0f0e0d0c0b0a0908)
  (i64.const 0x0807060504030201) (i64.const 0x000f0e0d0c0b0a09)
  (i64.const 0x0807060504030201) (i64.const 0x000f0e0d0c0b0a09)
  (i32.const 0)) (i64.const 0x0908070605040302))
(assert_return (invoke "compose"
  (i64.const 0x0706050403020100) (i64.const 0x0f0e0d0c0b0a0908)
  (i64.const 0x0807060504030201) (i64.const 0x000f0e0d0c0b0a09)
  (i64.const 0x0807060504030201) (i64.const 0x000f0e0d0c0b0a09)
  (i32.const 1)) (i64.const 0x01000f0e0d0c0b0a))
;; validation still bites under the proposal: an i32 index
;; operand and a missing index operand are both rejected
(assert_invalid
  (module (func (param v128) (result v128)
    (i8x16.relaxed_swizzle (local.get 0) (i32.const 0))))
  "type mismatch")
(assert_invalid
  (module (func (param v128) (result v128)
    (i8x16.relaxed_swizzle (local.get 0))))
  "type mismatch")
