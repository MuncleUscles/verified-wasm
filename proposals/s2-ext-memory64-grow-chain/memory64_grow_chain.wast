;; Memory64 iterated growth: one-page memory.grow steps
;; climb to the declared maximum and then fail atomically
;; with -1, leaving the size at the cap; grown pages are
;; zero-filled and old bytes survive. Strict Core 2.0
;; rejects i64 memories; the memory64 proposal alone
;; accepts this module.
(module
  (memory i64 1 3)
  (func (export "size") (result i64) (memory.size))
  (func (export "grow1") (result i64)
    (memory.grow (i64.const 1)))
  (func (export "put") (param i64 i32)
    (i32.store8 (local.get 0) (local.get 1)))
  (func (export "get") (param i64) (result i32)
    (i32.load8_u (local.get 0))))
(assert_return (invoke "size") (i64.const 1))
(assert_return (invoke "put" (i64.const 65535) (i32.const 0x5a)))
;; step 1: 1 -> 2 pages, old size returned
(assert_return (invoke "grow1") (i64.const 1))
(assert_return (invoke "size") (i64.const 2))
(assert_return (invoke "get" (i64.const 65535)) (i32.const 0x5a))
(assert_return (invoke "get" (i64.const 65536)) (i32.const 0))
;; step 2: 2 -> 3 pages, reaching the cap
(assert_return (invoke "grow1") (i64.const 2))
(assert_return (invoke "size") (i64.const 3))
(assert_return (invoke "get" (i64.const 196607)) (i32.const 0))
;; step 3: past the cap, fails and size stays at the cap
(assert_return (invoke "grow1") (i64.const -1))
(assert_return (invoke "size") (i64.const 3))
;; further steps keep failing atomically
(assert_return (invoke "grow1") (i64.const -1))
(assert_return (invoke "size") (i64.const 3))
(assert_return (invoke "get" (i64.const 65535)) (i32.const 0x5a))
(assert_trap (invoke "get" (i64.const 196608))
  "out of bounds memory access")
