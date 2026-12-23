;; Custom-page-sizes iterated growth: one-page memory.grow
;; steps on ten one-byte pages climb to the declared
;; maximum of 13 and then fail atomically with -1, leaving
;; the size at the cap; grown bytes are zero-filled and old
;; bytes survive. Rejected by strict Core-2.0 wasmtime;
;; accepted with only custom-page-sizes enabled.
(module
  (memory 10 13 (pagesize 1))
  (func (export "size") (result i32) (memory.size))
  (func (export "grow1") (result i32)
    (memory.grow (i32.const 1)))
  (func (export "put8") (param i32 i32)
    (i32.store8 (local.get 0) (local.get 1)))
  (func (export "get8") (param i32) (result i32)
    (i32.load8_u (local.get 0))))
(assert_return (invoke "put8" (i32.const 9) (i32.const 77)))
(assert_return (invoke "grow1") (i32.const 10))
(assert_return (invoke "size") (i32.const 11))
(assert_return (invoke "get8" (i32.const 9)) (i32.const 77))
(assert_return (invoke "get8" (i32.const 10)) (i32.const 0))
(assert_return (invoke "grow1") (i32.const 11))
(assert_return (invoke "grow1") (i32.const 12))
(assert_return (invoke "size") (i32.const 13))
;; past the cap: fails and size stays at the cap
(assert_return (invoke "grow1") (i32.const -1))
(assert_return (invoke "size") (i32.const 13))
(assert_return (invoke "grow1") (i32.const -1))
(assert_return (invoke "size") (i32.const 13))
(assert_return (invoke "get8" (i32.const 12)) (i32.const 0))
(assert_trap (invoke "get8" (i32.const 13))
  "out of bounds memory access")
