;; Extended-const data offset probe. Rejected by strict Core-2.0
;; wasmtime; accepted with only extended-const enabled.
(module
  (memory 1)
  (data (i32.add (i32.const 40) (i32.const 2)) "hello")
  (data (i32.sub (i32.const 100) (i32.const 8)) "world")
  (func (export "load") (param i32) (result i32)
    (i32.load8_u (local.get 0))))
(assert_return (invoke "load" (i32.const 42)) (i32.const 104))
(assert_return (invoke "load" (i32.const 92)) (i32.const 119))
(assert_invalid
  (module (memory 1) (data (i32.div_s (i32.const 4) (i32.const 2)) "x"))
  "constant expression required")
