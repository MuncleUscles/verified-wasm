;; memory64 grow byte content: existing bytes are
;; preserved, the grown pages read as zero, and a grow
;; past the declared maximum fails atomically.
(module
  (memory i64 1 2)
  (func (export "grow") (param i64) (result i64)
    (memory.grow (local.get 0)))
  (func (export "put") (param i64 i32)
    (i32.store8 (local.get 0) (local.get 1)))
  (func (export "get") (param i64) (result i32)
    (i32.load8_u (local.get 0))))
(assert_return (invoke "put" (i64.const 65535) (i32.const 0x5a)))
(assert_return (invoke "grow" (i64.const 1)) (i64.const 1))
(assert_return (invoke "get" (i64.const 65535)) (i32.const 0x5a))
(assert_return (invoke "get" (i64.const 65536)) (i32.const 0))
(assert_return (invoke "get" (i64.const 131071)) (i32.const 0))
(assert_return (invoke "grow" (i64.const 1)) (i64.const -1))
(assert_return (invoke "get" (i64.const 65535)) (i32.const 0x5a))
(assert_trap (invoke "get" (i64.const 131072))
  "out of bounds memory access")
