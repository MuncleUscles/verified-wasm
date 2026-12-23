;; Stage-1 wide-arithmetic validation probe: the four-limb and
;; wide-multiply stack shapes [i64 i64 i64 i64] -> [i64 i64] and
;; [i64 i64] -> [i64 i64], plus mistyped and short-stack rejects.
;; Strict Core 2.0 rejects every module below (no such opcodes);
;; the wide-arithmetic feature accepts them.
(module
  (func (export "add") (param i64 i64 i64 i64) (result i64 i64)
    local.get 0 local.get 1 local.get 2 local.get 3 i64.add128)
  (func (export "sub") (param i64 i64 i64 i64) (result i64 i64)
    local.get 0 local.get 1 local.get 2 local.get 3 i64.sub128)
  (func (export "signed") (param i64 i64) (result i64 i64)
    local.get 0 local.get 1 i64.mul_wide_s)
  (func (export "unsigned") (param i64 i64) (result i64 i64)
    local.get 0 local.get 1 i64.mul_wide_u))

(assert_return (invoke "add" (i64.const -1) (i64.const 7)
    (i64.const 3) (i64.const 11))
  (i64.const 2) (i64.const 19))
(assert_return (invoke "add" (i64.const -1) (i64.const -1)
    (i64.const 1) (i64.const 0))
  (i64.const 0) (i64.const 0))
(assert_return (invoke "sub" (i64.const 2) (i64.const 19)
    (i64.const 3) (i64.const 11))
  (i64.const -1) (i64.const 7))
(assert_return (invoke "sub" (i64.const 0) (i64.const 0)
    (i64.const 1) (i64.const 0))
  (i64.const -1) (i64.const -1))
(assert_return (invoke "signed" (i64.const -3) (i64.const 5))
  (i64.const -15) (i64.const -1))
(assert_return (invoke "signed" (i64.const -1) (i64.const 2))
  (i64.const -2) (i64.const -1))
(assert_return (invoke "unsigned" (i64.const -1) (i64.const 2))
  (i64.const -2) (i64.const 1))
(assert_return (invoke "unsigned" (i64.const -1) (i64.const -1))
  (i64.const 1) (i64.const -2))

;; An i32 limb does not satisfy the [i64 i64 i64 i64] shape.
(assert_invalid
  (module
    (func (param i64 i64 i64 i32) (result i64 i64)
      local.get 0 local.get 1 local.get 2 local.get 3 i64.add128))
  "type mismatch")
;; Three limbs are one short of the four-limb shape.
(assert_invalid
  (module
    (func (param i64 i64 i64) (result i64 i64)
      local.get 0 local.get 1 local.get 2 i64.sub128))
  "type mismatch")
;; An f64 factor does not satisfy the [i64 i64] shape.
(assert_invalid
  (module
    (func (param i64 f64) (result i64 i64)
      local.get 0 local.get 1 i64.mul_wide_u))
  "type mismatch")
