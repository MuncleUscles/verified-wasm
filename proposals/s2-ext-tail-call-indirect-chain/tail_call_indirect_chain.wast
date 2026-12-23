;; A three-function return_call_indirect cycle through the
;; table: slot 0 tail-calls slot 1, slot 1 tail-calls
;; slot 2 and slot 2 tail-calls slot 0, each dispatch
;; adding its own amount to the accumulator. A chain of
;; any length reuses one frame, so 99999 dispatches
;; complete without growing the call stack. Strict Core
;; 2.0 rejects return_call_indirect; the tail-call
;; proposal alone accepts this module.
(module
  (type $t (func (param i32 i32) (result i32)))
  (table 3 funcref)
  (func $a (type $t)
    (if (result i32) (i32.eqz (local.get 0))
      (then (local.get 1))
      (else
        (return_call_indirect (type $t)
          (i32.sub (local.get 0) (i32.const 1))
          (i32.add (local.get 1) (i32.const 1))
          (i32.const 1)))))
  (func $b (type $t)
    (if (result i32) (i32.eqz (local.get 0))
      (then (local.get 1))
      (else
        (return_call_indirect (type $t)
          (i32.sub (local.get 0) (i32.const 1))
          (i32.add (local.get 1) (i32.const 2))
          (i32.const 2)))))
  (func $c (type $t)
    (if (result i32) (i32.eqz (local.get 0))
      (then (local.get 1))
      (else
        (return_call_indirect (type $t)
          (i32.sub (local.get 0) (i32.const 1))
          (i32.add (local.get 1) (i32.const 3))
          (i32.const 0)))))
  (func (export "chain") (param i32 i32) (result i32)
    (return_call_indirect (type $t)
      (local.get 0) (local.get 1) (i32.const 0)))
  (func (export "oob") (result i32)
    (return_call_indirect (type $t)
      (i32.const 0) (i32.const 0) (i32.const 3)))
  (elem (i32.const 0) $a $b $c))
(assert_return (invoke "chain" (i32.const 0) (i32.const 10))
  (i32.const 10))
(assert_return (invoke "chain" (i32.const 1) (i32.const 10))
  (i32.const 11))
(assert_return (invoke "chain" (i32.const 2) (i32.const 10))
  (i32.const 13))
(assert_return (invoke "chain" (i32.const 3) (i32.const 10))
  (i32.const 16))
(assert_return (invoke "chain" (i32.const 4) (i32.const 10))
  (i32.const 17))
(assert_return (invoke "chain" (i32.const 99999) (i32.const 0))
  (i32.const 199998))
(assert_return (invoke "chain" (i32.const 100000) (i32.const 0))
  (i32.const 199999))
(assert_trap (invoke "oob")
  "undefined element: out of bounds table access")
(assert_invalid
  (module
    (type $t (func (result i64)))
    (table 1 funcref)
    (func (result i32)
      (return_call_indirect (type $t) (i32.const 0))))
  "type mismatch")
