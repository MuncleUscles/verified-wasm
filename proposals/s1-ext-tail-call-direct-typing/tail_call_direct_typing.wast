;; Tail-call direct typing probe: return_call resolves
;; its callee by function index; a resolved call
;; tail-calls, an unknown index and a result mismatch
;; reject at validation. Rejected by strict Core-2.0
;; wasmtime; accepted with only tail-call enabled.
(module
  (func $inc (param i32) (result i32)
    (i32.add (local.get 0) (i32.const 1)))
  (func (export "via") (param i32) (result i32)
    (return_call $inc (local.get 0))))
(assert_return (invoke "via" (i32.const 41)) (i32.const 42))
(assert_invalid
  (module
    (func (param i32) (result i64)
      (return_call 1 (local.get 0))))
  "unknown function")
(assert_invalid
  (module
    (func $g (param i32) (result i64)
      (i64.extend_i32_s (local.get 0)))
    (func (param i32) (result i32)
      (return_call $g (local.get 0))))
  "type mismatch")
