;; i8x16.relaxed_swizzle with in-range indices only: every index byte
;; below is below 16, so all implementations the relaxed-simd
;; proposal allows agree on these results. The deterministic zeroing
;; refinement for out-of-range indices is committed in the contract
;; and deliberately not asserted here. Operands pass as low/high i64
;; halves (lane 0 is the low byte); the last scalar selects the
;; observed half of the result, 0 for low and 1 for high, so each
;; pair of assertions checks the complete 128-bit result.
(module
  (func $pair (param $low i64) (param $high i64) (result v128)
    (i64x2.replace_lane 1 (i64x2.splat (local.get $low)) (local.get $high)))
  (func (export "swizzle") (param i64 i64 i64 i64 i32) (result i64)
    (local $chosen v128)
    (local.set $chosen
      (i8x16.relaxed_swizzle
        (call $pair (local.get 0) (local.get 1))
        (call $pair (local.get 2) (local.get 3))))
    (select (i64x2.extract_lane 1 (local.get $chosen))
            (i64x2.extract_lane 0 (local.get $chosen))
            (local.get 4))))
;; identity index returns the operand
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x0706050403020100) (i64.const 0x0f0e0d0c0b0a0908) (i32.const 0)) (i64.const 0x1716151413121110))
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x0706050403020100) (i64.const 0x0f0e0d0c0b0a0908) (i32.const 1)) (i64.const 0x1f1e1d1c1b1a1918))
;; reverse index
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x08090a0b0c0d0e0f) (i64.const 0x0001020304050607) (i32.const 0)) (i64.const 0x18191a1b1c1d1e1f))
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x08090a0b0c0d0e0f) (i64.const 0x0001020304050607) (i32.const 1)) (i64.const 0x1011121314151617))
;; rotate-by-one index
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x0807060504030201) (i64.const 0x000f0e0d0c0b0a09) (i32.const 0)) (i64.const 0x1817161514131211))
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x0807060504030201) (i64.const 0x000f0e0d0c0b0a09) (i32.const 1)) (i64.const 0x101f1e1d1c1b1a19))
;; broadcast lane 0
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x0000000000000000) (i64.const 0x0000000000000000) (i32.const 0)) (i64.const 0x1010101010101010))
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x0000000000000000) (i64.const 0x0000000000000000) (i32.const 1)) (i64.const 0x1010101010101010))
;; broadcast lane 15
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x0f0f0f0f0f0f0f0f) (i64.const 0x0f0f0f0f0f0f0f0f) (i32.const 0)) (i64.const 0x1f1f1f1f1f1f1f1f))
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x0f0f0f0f0f0f0f0f) (i64.const 0x0f0f0f0f0f0f0f0f) (i32.const 1)) (i64.const 0x1f1f1f1f1f1f1f1f))
;; even lanes then odd lanes
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x0e0c0a0806040200) (i64.const 0x0f0d0b0907050301) (i32.const 0)) (i64.const 0x1e1c1a1816141210))
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x0e0c0a0806040200) (i64.const 0x0f0d0b0907050301) (i32.const 1)) (i64.const 0x1f1d1b1917151311))
;; duplicated adjacent lanes
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x0303020201010000) (i64.const 0x0707060605050404) (i32.const 0)) (i64.const 0x1313121211111010))
(assert_return (invoke "swizzle" (i64.const 0x1716151413121110) (i64.const 0x1f1e1d1c1b1a1918) (i64.const 0x0303020201010000) (i64.const 0x0707060605050404) (i32.const 1)) (i64.const 0x1717161615151414))
;; identity on a second operand
(assert_return (invoke "swizzle" (i64.const 0xb1aaa39c958e8780) (i64.const 0xe9e2dbd4cdc6bfb8) (i64.const 0x0706050403020100) (i64.const 0x0f0e0d0c0b0a0908) (i32.const 0)) (i64.const 0xb1aaa39c958e8780))
(assert_return (invoke "swizzle" (i64.const 0xb1aaa39c958e8780) (i64.const 0xe9e2dbd4cdc6bfb8) (i64.const 0x0706050403020100) (i64.const 0x0f0e0d0c0b0a0908) (i32.const 1)) (i64.const 0xe9e2dbd4cdc6bfb8))
;; reverse on a second operand
(assert_return (invoke "swizzle" (i64.const 0xb1aaa39c958e8780) (i64.const 0xe9e2dbd4cdc6bfb8) (i64.const 0x08090a0b0c0d0e0f) (i64.const 0x0001020304050607) (i32.const 0)) (i64.const 0xb8bfc6cdd4dbe2e9))
(assert_return (invoke "swizzle" (i64.const 0xb1aaa39c958e8780) (i64.const 0xe9e2dbd4cdc6bfb8) (i64.const 0x08090a0b0c0d0e0f) (i64.const 0x0001020304050607) (i32.const 1)) (i64.const 0x80878e959ca3aab1))
;; even/odd on a second operand
(assert_return (invoke "swizzle" (i64.const 0xb1aaa39c958e8780) (i64.const 0xe9e2dbd4cdc6bfb8) (i64.const 0x0e0c0a0806040200) (i64.const 0x0f0d0b0907050301) (i32.const 0)) (i64.const 0xe2d4c6b8aa9c8e80))
(assert_return (invoke "swizzle" (i64.const 0xb1aaa39c958e8780) (i64.const 0xe9e2dbd4cdc6bfb8) (i64.const 0x0e0c0a0806040200) (i64.const 0x0f0d0b0907050301) (i32.const 1)) (i64.const 0xe9dbcdbfb1a39587))
;; rotate on a second operand
(assert_return (invoke "swizzle" (i64.const 0xb1aaa39c958e8780) (i64.const 0xe9e2dbd4cdc6bfb8) (i64.const 0x0807060504030201) (i64.const 0x000f0e0d0c0b0a09) (i32.const 0)) (i64.const 0xb8b1aaa39c958e87))
(assert_return (invoke "swizzle" (i64.const 0xb1aaa39c958e8780) (i64.const 0xe9e2dbd4cdc6bfb8) (i64.const 0x0807060504030201) (i64.const 0x000f0e0d0c0b0a09) (i32.const 1)) (i64.const 0x80e9e2dbd4cdc6bf))
;; broadcast lane 7
(assert_return (invoke "swizzle" (i64.const 0xb1aaa39c958e8780) (i64.const 0xe9e2dbd4cdc6bfb8) (i64.const 0x0707070707070707) (i64.const 0x0707070707070707) (i32.const 0)) (i64.const 0xb1b1b1b1b1b1b1b1))
(assert_return (invoke "swizzle" (i64.const 0xb1aaa39c958e8780) (i64.const 0xe9e2dbd4cdc6bfb8) (i64.const 0x0707070707070707) (i64.const 0x0707070707070707) (i32.const 1)) (i64.const 0xb1b1b1b1b1b1b1b1))
