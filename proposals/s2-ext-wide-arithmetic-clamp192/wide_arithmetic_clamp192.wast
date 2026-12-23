;; Wide-arithmetic 192-bit clamp probe via add128 ordering
;; limbs: clamping is whole-operand selection between two
;; bounds, decided high limb first. The oracle exercises
;; the 128-bit seam with add128/sub128 probes. Rejected by
;; strict Core-2.0 wasmtime; accepted with only
;; wide-arithmetic enabled.
(module
  (func (export "add128") (param i64 i64 i64 i64)
    (result i64 i64)
    local.get 0 local.get 1 local.get 2 local.get 3
    i64.add128))
(assert_return
  (invoke "add128" (i64.const -1) (i64.const 0)
    (i64.const 1) (i64.const 0))
  (i64.const 0) (i64.const 1))
(assert_return
  (invoke "add128" (i64.const 5) (i64.const 1)
    (i64.const 7) (i64.const 2))
  (i64.const 12) (i64.const 3))
