;; Tail-call indirect table typing probe: return_call_indirect
;; resolves its table and type indices; a resolved call
;; tail-calls, an unknown table or type index rejects at
;; validation, and a result mismatch rejects. Rejected by
;; strict Core-2.0 wasmtime; accepted with only tail-call
;; enabled.
(module
  (type $unary (func (param i32) (result i32)))
  (table 4 funcref)
  (func $inc (type $unary)
    (i32.add (local.get 0) (i32.const 1)))
  (func (export "via") (param i32) (result i32)
    (return_call_indirect (type $unary)
      (local.get 0) (i32.const 0)))
  (elem (i32.const 0) $inc))
(assert_return (invoke "via" (i32.const 41)) (i32.const 42))
(assert_invalid
  (module
    (type $unary (func (param i32) (result i32)))
    (table 4 funcref)
    (func (param i32) (result i32)
      (return_call_indirect 1 (type $unary)
        (local.get 0) (i32.const 0))))
  "unknown table")
(assert_invalid
  (module
    (type $unary (func (param i32) (result i32)))
    (table 4 funcref)
    (func (param i32) (result i64)
      (return_call_indirect (type $unary)
        (local.get 0) (i32.const 0))))
  "type mismatch")
