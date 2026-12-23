;; Wide-arithmetic 256-bit clamp probe via add128 seam:
;; whole-operand selection between bounds, top limb first.
;; Rejected by strict Core-2.0 wasmtime; accepted with only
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
