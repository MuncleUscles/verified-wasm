;; Multi-memory iterated growth: one-page memory.grow
;; steps on the second memory climb to its declared
;; maximum and then fail atomically with -1, while the
;; first memory never changes size. Rejected by strict
;; Core-2.0 wasmtime; accepted with only multi-memory
;; enabled.
(module
  (memory $a 1 2)
  (memory $b 1 3)
  (func (export "size_a") (result i32) (memory.size $a))
  (func (export "size_b") (result i32) (memory.size $b))
  (func (export "grow_b") (result i32)
    (memory.grow $b (i32.const 1)))
  (func (export "put_b") (param i32 i32)
    (i32.store8 $b (local.get 0) (local.get 1)))
  (func (export "get_b") (param i32) (result i32)
    (i32.load8_u $b (local.get 0))))
(assert_return (invoke "put_b" (i32.const 65535) (i32.const 90)))
(assert_return (invoke "grow_b") (i32.const 1))
(assert_return (invoke "size_b") (i32.const 2))
(assert_return (invoke "size_a") (i32.const 1))
(assert_return (invoke "get_b" (i32.const 65535)) (i32.const 90))
(assert_return (invoke "get_b" (i32.const 65536)) (i32.const 0))
(assert_return (invoke "grow_b") (i32.const 2))
(assert_return (invoke "size_b") (i32.const 3))
;; past the cap: fails, both sizes unchanged
(assert_return (invoke "grow_b") (i32.const -1))
(assert_return (invoke "size_b") (i32.const 3))
(assert_return (invoke "size_a") (i32.const 1))
(assert_return (invoke "grow_b") (i32.const -1))
(assert_return (invoke "size_b") (i32.const 3))
(assert_trap (invoke "get_b" (i32.const 196608))
  "out of bounds memory access")
