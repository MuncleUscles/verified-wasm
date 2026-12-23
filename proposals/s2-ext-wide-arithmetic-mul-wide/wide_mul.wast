;; i64.mul_wide_u / i64.mul_wide_s: full 128-bit product, low
;; limb first. Rejected by strict Core 2.0, accepted with only
;; the wide-arithmetic proposal enabled.
(module
  (func (export "unsigned") (param i64 i64) (result i64 i64)
    local.get 0 local.get 1 i64.mul_wide_u)
  (func (export "signed") (param i64 i64) (result i64 i64)
    local.get 0 local.get 1 i64.mul_wide_s))
(assert_return (invoke "unsigned" (i64.const 0) (i64.const -1))
  (i64.const 0) (i64.const 0))
(assert_return (invoke "unsigned" (i64.const -1) (i64.const 2))
  (i64.const -2) (i64.const 1))
(assert_return (invoke "unsigned" (i64.const -1) (i64.const -1))
  (i64.const 1) (i64.const -2))
(assert_return
  (invoke "unsigned" (i64.const 4294967296) (i64.const 4294967296))
  (i64.const 0) (i64.const 1))
(assert_return (invoke "signed" (i64.const -1) (i64.const 2))
  (i64.const -2) (i64.const -1))
(assert_return (invoke "signed" (i64.const -1) (i64.const -1))
  (i64.const 1) (i64.const 0))
(assert_return (invoke "signed" (i64.const -3) (i64.const 7))
  (i64.const -21) (i64.const -1))
(assert_return
  (invoke "signed" (i64.const -9223372036854775808) (i64.const -1))
  (i64.const -9223372036854775808) (i64.const 0))
(assert_return
  (invoke "signed" (i64.const 4294967296) (i64.const 4294967296))
  (i64.const 0) (i64.const 1))
