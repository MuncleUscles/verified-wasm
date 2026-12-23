;; Wide-arithmetic 192-bit comparison probe via the add128
;; carry behaviour the three-limb ordering is built on: the
;; low limbs carry into the middle limb exactly when the
;; unsigned low sum wraps. Rejected by strict Core-2.0
;; wasmtime; accepted with only wide-arithmetic enabled.
(module
  (func (export "add128") (param i64 i64 i64 i64) (result i64 i64)
    local.get 0 local.get 1 local.get 2 local.get 3
    i64.add128)
  (func (export "sub128") (param i64 i64 i64 i64) (result i64 i64)
    local.get 0 local.get 1 local.get 2 local.get 3
    i64.sub128))
;; maximal low limb plus one carries into the middle limb
(assert_return (invoke "add128" (i64.const -1) (i64.const 7)
                             (i64.const 1) (i64.const 0))
               (i64.const 0) (i64.const 8))
;; no carry when the low sum stays in range
(assert_return (invoke "add128" (i64.const 5) (i64.const 7)
                             (i64.const 6) (i64.const 0))
               (i64.const 11) (i64.const 7))
;; borrow out of the middle limb on subtraction
(assert_return (invoke "sub128" (i64.const 0) (i64.const 7)
                             (i64.const 1) (i64.const 0))
               (i64.const -1) (i64.const 6))
