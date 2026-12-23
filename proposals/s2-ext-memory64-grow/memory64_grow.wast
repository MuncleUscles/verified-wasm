;; memory64 grow/size at i64 width: success returns the old page
;; count, passing the declared maximum returns -1 atomically, and
;; a zero delta returns the current size.
(module
  (memory i64 1 3)
  (func (export "size") (result i64) (memory.size))
  (func (export "grow") (param i64) (result i64)
    (memory.grow (local.get 0)))
  (func (export "put") (param i64 i32)
    (i32.store8 (local.get 0) (local.get 1)))
  (func (export "get") (param i64) (result i32)
    (i32.load8_u (local.get 0))))

(assert_return (invoke "size") (i64.const 1))
(assert_return (invoke "grow" (i64.const 2)) (i64.const 1))
(assert_return (invoke "size") (i64.const 3))
(assert_return (invoke "put" (i64.const 196607) (i32.const 0x5a)))
(assert_return (invoke "get" (i64.const 196607)) (i32.const 0x5a))
(assert_return (invoke "grow" (i64.const 1)) (i64.const -1))
(assert_return (invoke "size") (i64.const 3))
(assert_return (invoke "grow" (i64.const 0)) (i64.const 3))
(assert_return (invoke "grow" (i64.const -1)) (i64.const -1))
(assert_return (invoke "size") (i64.const 3))
(assert_return (invoke "get" (i64.const 196607)) (i32.const 0x5a))
(assert_trap (invoke "get" (i64.const 196608))
  "out of bounds memory access")
