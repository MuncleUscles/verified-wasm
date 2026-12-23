;; Tail call return value probe. Rejected by strict Core-2.0
;; wasmtime; accepted with only tail-call enabled.
(module
  (func $leaf (result i64) (i64.const 42))
  (func (export "run") (result i64)
    (return_call $leaf)))
(assert_return (invoke "run") (i64.const 42))
(assert_invalid
  (module
    (func $leaf (result i64) (i64.const 42))
    (func (result i32) (return_call $leaf)))
  "type mismatch")
