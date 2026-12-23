;; Extended-const data offset probe. Rejected by strict Core-2.0
;; wasmtime; accepted with only extended-const enabled.
(module
  (memory 1)
  (data (i32.add (i32.const 8) (i32.const 8)) "hello")
  (func (export "load") (param i32) (result i32)
    (i32.load8_u (local.get 0))))
(assert_return (invoke "load" (i32.const 16)) (i32.const 104))
(assert_return (invoke "load" (i32.const 20)) (i32.const 111))
