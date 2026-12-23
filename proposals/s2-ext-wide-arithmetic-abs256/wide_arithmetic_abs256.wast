;; Wide-arithmetic 256-bit absolute value probe via
;; sub128: negating a limb pair is zero minus the pair,
;; selected exactly when the sign bit of the top limb is
;; set, with borrow crossing the 128-bit seam exactly when
;; the lower pair is zero. Rejected by strict Core-2.0
;; wasmtime; accepted with only wide-arithmetic enabled.
(module
  (func (export "neg128") (param i64 i64) (result i64 i64)
    (i64.const 0) (i64.const 0)
    local.get 0 local.get 1
    i64.sub128))
;; minus one (all-ones pair) negates to one
(assert_return (invoke "neg128" (i64.const -1) (i64.const -1))
               (i64.const 1) (i64.const 0))
;; zero negates to zero
(assert_return (invoke "neg128" (i64.const 0) (i64.const 0))
               (i64.const 0) (i64.const 0))
;; the most negative pair negates to itself
(assert_return
  (invoke "neg128" (i64.const 0) (i64.const -9223372036854775808))
  (i64.const 0) (i64.const -9223372036854775808))
;; a zero low limb borrows from the next limb
(assert_return (invoke "neg128" (i64.const 0) (i64.const 1))
               (i64.const 0) (i64.const -1))
