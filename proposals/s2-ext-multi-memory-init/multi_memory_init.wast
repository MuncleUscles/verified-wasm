;; Multi-memory memory.init probe. Rejected by strict Core-2.0
;; wasmtime; accepted with only multi-memory enabled.
(module
  (memory $a 1)
  (memory $b 2)
  (data $seg "hello world")
  (func (export "init_b") (param i32 i32 i32)
    (memory.init $b $seg (local.get 0) (local.get 1) (local.get 2)))
  (func (export "load_b") (param i32) (result i32)
    (i32.load8_u $b (local.get 0))))
(assert_return (invoke "init_b" (i32.const 131066) (i32.const 0) (i32.const 6)))
(assert_return (invoke "load_b" (i32.const 131066)) (i32.const 104))
(assert_trap (invoke "init_b" (i32.const 131067) (i32.const 0) (i32.const 6))
  "out of bounds memory access")
