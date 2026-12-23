;; Tail-call stack typing: extra caller values below the
;; callee parameters are discarded, the indirect form consumes
;; an i32 table index above the parameters, and the callee
;; results must equal the caller return type. Rejected by
;; strict Core 2.0, accepted with only the tail-call proposal.
(module
  (type $unary (func (param i32) (result i32)))
  (func $inc (type $unary)
    (i32.add (local.get 0) (i32.const 1)))
  (table 1 funcref)
  (elem (i32.const 0) $inc)
  (func (export "direct") (param i32) (result i32)
    (f64.const 1.5)
    (return_call $inc (local.get 0)))
  (func (export "indirect") (param i32) (result i32)
    (f64.const 2.5)
    (return_call_indirect (type $unary)
      (local.get 0) (i32.const 0))))
(assert_return (invoke "direct" (i32.const 41)) (i32.const 42))
(assert_return (invoke "indirect" (i32.const 41)) (i32.const 42))
(assert_invalid
  (module
    (func $g (result i64) (i64.const 1))
    (func (result i32) (return_call $g)))
  "type mismatch")
(assert_invalid
  (module
    (type $unary (func (param i32) (result i32)))
    (table 1 funcref)
    (func (param i32) (result i32)
      (return_call_indirect (type $unary)
        (local.get 0) (i64.const 0))))
  "type mismatch")
