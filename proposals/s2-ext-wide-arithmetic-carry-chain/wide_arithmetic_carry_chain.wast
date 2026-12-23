;; Carry/borrow chain composition for i64.add128 / i64.sub128:
;; the low limb's carry or borrow crosses into the high limb
;; exactly once, whole operations invert each other modulo 2^128,
;; and max-limb chains wrap at the top. Operand order is
;; (a_lo, a_hi, b_lo, b_hi); results are (lo, hi). The all-ones
;; limb is written -1.
(module
  (func (export "add") (param i64 i64 i64 i64) (result i64 i64)
    local.get 0 local.get 1 local.get 2 local.get 3 i64.add128)
  (func (export "sub") (param i64 i64 i64 i64) (result i64 i64)
    local.get 0 local.get 1 local.get 2 local.get 3 i64.sub128)
  ;; (a + b) - b, composed in one function
  (func (export "add_then_sub") (param i64 i64 i64 i64)
      (result i64 i64) (local i64 i64)
    local.get 0 local.get 1 local.get 2 local.get 3 i64.add128
    local.set 5 local.set 4
    local.get 4 local.get 5 local.get 2 local.get 3 i64.sub128)
  ;; (a - b) + b, composed in one function
  (func (export "sub_then_add") (param i64 i64 i64 i64)
      (result i64 i64) (local i64 i64)
    local.get 0 local.get 1 local.get 2 local.get 3 i64.sub128
    local.set 5 local.set 4
    local.get 4 local.get 5 local.get 2 local.get 3 i64.add128))

;; low carry crosses into the high limb: (max, 5) + (2, 7)
(assert_return (invoke "add" (i64.const -1) (i64.const 5)
    (i64.const 2) (i64.const 7))
  (i64.const 1) (i64.const 13))
;; no low carry: high limbs simply add
(assert_return (invoke "add" (i64.const 5) (i64.const 6)
    (i64.const 7) (i64.const 8))
  (i64.const 12) (i64.const 14))
;; carry out of the top limb wraps the whole 128-bit value
(assert_return (invoke "add" (i64.const -1) (i64.const -1)
    (i64.const 1) (i64.const 0))
  (i64.const 0) (i64.const 0))
;; zero identity on both sides
(assert_return (invoke "add" (i64.const -1) (i64.const 7)
    (i64.const 0) (i64.const 0))
  (i64.const -1) (i64.const 7))
(assert_return (invoke "add" (i64.const 0) (i64.const 0)
    (i64.const -1) (i64.const 7))
  (i64.const -1) (i64.const 7))
;; low borrow is charged against the high limb: (2, 19) - (3, 11)
(assert_return (invoke "sub" (i64.const 2) (i64.const 19)
    (i64.const 3) (i64.const 11))
  (i64.const -1) (i64.const 7))
;; borrow chain through a zero low limb: (0, 1) - (1, 0)
(assert_return (invoke "sub" (i64.const 0) (i64.const 1)
    (i64.const 1) (i64.const 0))
  (i64.const -1) (i64.const 0))
;; borrow past the top wraps: (0, 0) - (1, 0)
(assert_return (invoke "sub" (i64.const 0) (i64.const 0)
    (i64.const 1) (i64.const 0))
  (i64.const -1) (i64.const -1))
;; self-subtraction is zero with no borrow; equal low limbs
;; borrow nothing
(assert_return (invoke "sub" (i64.const -1) (i64.const 7)
    (i64.const -1) (i64.const 7))
  (i64.const 0) (i64.const 0))
(assert_return (invoke "sub" (i64.const 10) (i64.const 3)
    (i64.const 3) (i64.const 1))
  (i64.const 7) (i64.const 2))
;; inverse chains, including across the wrap boundary
(assert_return (invoke "add_then_sub" (i64.const -1) (i64.const -1)
    (i64.const 1) (i64.const 0))
  (i64.const -1) (i64.const -1))
(assert_return (invoke "add_then_sub" (i64.const -1) (i64.const 7)
    (i64.const 3) (i64.const 11))
  (i64.const -1) (i64.const 7))
(assert_return (invoke "sub_then_add" (i64.const 2) (i64.const 19)
    (i64.const 3) (i64.const 11))
  (i64.const 2) (i64.const 19))
(assert_return (invoke "sub_then_add" (i64.const 0) (i64.const 0)
    (i64.const 1) (i64.const 0))
  (i64.const 0) (i64.const 0))
