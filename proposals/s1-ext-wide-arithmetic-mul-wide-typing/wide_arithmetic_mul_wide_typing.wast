;; Wide-multiplication stack typing: i64.mul_wide_u and
;; i64.mul_wide_s each consume two i64 operands and produce
;; two i64 result limbs (low below, high on top), preserving
;; any extra caller value below the operands. Rejected by
;; strict Core 2.0, accepted with only the wide-arithmetic
;; proposal.
(module
  (func (export "mulu") (param i64 i64) (result i64 i64)
    (i64.mul_wide_u (local.get 0) (local.get 1)))
  (func (export "muls") (param i64 i64) (result i64 i64)
    (i64.mul_wide_s (local.get 0) (local.get 1)))
  (func (export "extra") (param i64 i64) (result f64 i64 i64)
    (f64.const 1.5)
    (i64.mul_wide_u (local.get 0) (local.get 1))))
(assert_return (invoke "mulu" (i64.const 3) (i64.const 5))
  (i64.const 15) (i64.const 0))
;; 2^32 * 2^32 = 2^64: low limb 0, high limb 1
(assert_return
  (invoke "mulu" (i64.const 4294967296) (i64.const 4294967296))
  (i64.const 0) (i64.const 1))
;; unsigned (2^64 - 1)^2: low limb 1, high limb 2^64 - 2
(assert_return (invoke "mulu" (i64.const -1) (i64.const -1))
  (i64.const 1) (i64.const -2))
;; signed (-1) * (-1) = 1
(assert_return (invoke "muls" (i64.const -1) (i64.const -1))
  (i64.const 1) (i64.const 0))
;; signed (-2) * 3 = -6: low limb -6, high limb -1
(assert_return (invoke "muls" (i64.const -2) (i64.const 3))
  (i64.const -6) (i64.const -1))
;; extra caller value below the operands is preserved
(assert_return (invoke "extra" (i64.const 3) (i64.const 5))
  (f64.const 1.5) (i64.const 15) (i64.const 0))
;; a mistyped top operand has no typing
(assert_invalid
  (module
    (func (param i64 i32) (result i64 i64)
      (i64.mul_wide_u (local.get 0) (local.get 1))))
  "type mismatch")
;; one operand alone has no typing
(assert_invalid
  (module
    (func (param i64) (result i64 i64)
      (i64.mul_wide_s (local.get 0))))
  "type mismatch")
;; a one-i64 frame cannot absorb both result limbs
(assert_invalid
  (module
    (func (param i64 i64) (result i64)
      (i64.mul_wide_u (local.get 0) (local.get 1))))
  "type mismatch")
