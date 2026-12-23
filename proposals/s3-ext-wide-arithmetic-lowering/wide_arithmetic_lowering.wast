;; wide-arithmetic, one i64 result at a time: the low and the high limb of
;; every instruction, with carries, borrows and both signs.
(module
  (func (export "add_lo") (param i64 i64 i64 i64) (result i64)
    local.get 0 local.get 1 local.get 2 local.get 3 i64.add128 drop)
  (func (export "add_hi") (param i64 i64 i64 i64) (result i64) (local i64)
    local.get 0 local.get 1 local.get 2 local.get 3 i64.add128 local.set 4 drop local.get 4)
  (func (export "sub_lo") (param i64 i64 i64 i64) (result i64)
    local.get 0 local.get 1 local.get 2 local.get 3 i64.sub128 drop)
  (func (export "sub_hi") (param i64 i64 i64 i64) (result i64) (local i64)
    local.get 0 local.get 1 local.get 2 local.get 3 i64.sub128 local.set 4 drop local.get 4)
  (func (export "mulu_lo") (param i64 i64) (result i64) local.get 0 local.get 1 i64.mul_wide_u drop)
  (func (export "mulu_hi") (param i64 i64) (result i64) (local i64)
    local.get 0 local.get 1 i64.mul_wide_u local.set 2 drop local.get 2)
  (func (export "muls_lo") (param i64 i64) (result i64) local.get 0 local.get 1 i64.mul_wide_s drop)
  (func (export "muls_hi") (param i64 i64) (result i64) (local i64)
    local.get 0 local.get 1 i64.mul_wide_s local.set 2 drop local.get 2))

(assert_return (invoke "add_lo" (i64.const 1) (i64.const 2) (i64.const 3) (i64.const 4)) (i64.const 4))
(assert_return (invoke "add_hi" (i64.const 1) (i64.const 2) (i64.const 3) (i64.const 4)) (i64.const 6))
;; the low limbs carry
(assert_return (invoke "add_lo" (i64.const -1) (i64.const 0) (i64.const 1) (i64.const 0)) (i64.const 0))
(assert_return (invoke "add_hi" (i64.const -1) (i64.const 0) (i64.const 1) (i64.const 0)) (i64.const 1))
;; the largest sum without a carry
(assert_return (invoke "add_hi" (i64.const -2) (i64.const 0) (i64.const 1) (i64.const 0)) (i64.const 0))
;; the carry comes from bit 63 of both operands
(assert_return (invoke "add_hi" (i64.const 0x8000000000000000) (i64.const 5) (i64.const 0x8000000000000000) (i64.const 7)) (i64.const 13))
;; the carry ripples out of the high limb and wraps
(assert_return (invoke "add_hi" (i64.const -1) (i64.const -1) (i64.const 1) (i64.const 0)) (i64.const 0))
(assert_return (invoke "sub_lo" (i64.const 0) (i64.const 1) (i64.const 1) (i64.const 0)) (i64.const -1))
;; the low limbs borrow
(assert_return (invoke "sub_hi" (i64.const 0) (i64.const 1) (i64.const 1) (i64.const 0)) (i64.const 0))
;; equal low limbs do not borrow
(assert_return (invoke "sub_hi" (i64.const 9) (i64.const 5) (i64.const 9) (i64.const 3)) (i64.const 2))
;; the borrow is unsigned: -1 is the largest limb
(assert_return (invoke "sub_hi" (i64.const 1) (i64.const 0) (i64.const -1) (i64.const 0)) (i64.const -1))
(assert_return (invoke "sub_hi" (i64.const -1) (i64.const 0) (i64.const 1) (i64.const 0)) (i64.const 0))
;; the two products share a low limb and differ in the high one
(assert_return (invoke "mulu_lo" (i64.const -1) (i64.const -1)) (i64.const 1))
(assert_return (invoke "muls_lo" (i64.const -1) (i64.const -1)) (i64.const 1))
(assert_return (invoke "mulu_hi" (i64.const -1) (i64.const -1)) (i64.const -2))
(assert_return (invoke "muls_hi" (i64.const -1) (i64.const -1)) (i64.const 0))
(assert_return (invoke "mulu_hi" (i64.const -1) (i64.const 2)) (i64.const 1))
(assert_return (invoke "muls_hi" (i64.const -1) (i64.const 2)) (i64.const -1))
(assert_return (invoke "mulu_hi" (i64.const 0x8000000000000000) (i64.const 0x8000000000000000)) (i64.const 0x4000000000000000))
(assert_return (invoke "muls_hi" (i64.const 0x8000000000000000) (i64.const 0x7fffffffffffffff)) (i64.const 0xc000000000000000))

;; four i64 operands are required for add128, and the results are i64
(assert_invalid
  (module (func (param i64) (result i64 i64) local.get 0 local.get 0 local.get 0 i64.add128)) "type mismatch")
(assert_invalid
  (module (func (param i32 i64) (result i64 i64) local.get 0 local.get 1 i64.mul_wide_u)) "type mismatch")
