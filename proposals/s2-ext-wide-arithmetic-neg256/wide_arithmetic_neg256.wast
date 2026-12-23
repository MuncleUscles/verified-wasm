;; Wide-arithmetic 256-bit negation probe via sub128: each
;; 128-bit half negates as zero minus the pair, borrowing
;; across the limb boundary exactly as the four-limb
;; contract states. Rejected by strict Core-2.0 wasmtime;
;; accepted with only wide-arithmetic enabled.
(module
  (func (export "neg128") (param i64 i64) (result i64 i64)
    (i64.const 0) (i64.const 0)
    local.get 0 local.get 1
    i64.sub128))
;; negating one gives all-ones in both limbs
(assert_return (invoke "neg128" (i64.const 1) (i64.const 0))
               (i64.const -1) (i64.const -1))
;; negating zero gives zero
(assert_return (invoke "neg128" (i64.const 0) (i64.const 0))
               (i64.const 0) (i64.const 0))
;; a zero low limb borrows from the next limb
(assert_return (invoke "neg128" (i64.const 0) (i64.const 1))
               (i64.const 0) (i64.const -1))
;; minus one negates to one
(assert_return (invoke "neg128" (i64.const -1) (i64.const -1))
               (i64.const 1) (i64.const 0))
