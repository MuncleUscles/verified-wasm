;; Atomic rmw.sub at i64 addresses on a 64-bit memory: it
;; returns the old cell and leaves old - delta
;; (wrapping modulo 2^32). The oracle enables only memory64,
;; under which shared memories and atomic instructions
;; (threads) do not parse, so this probe exercises the same
;; i64-addressed read-modify-write transition with plain i32
;; load/store and arithmetic; a cell past the page end
;; traps. Rejected by strict Core 2.0; accepted with only
;; memory64 enabled.
(module
  (memory i64 1 1)
  (func (export "seed")
    (i32.store (i64.const 0) (i32.const 7)))
  (func (export "rmw") (param i64 i32) (result i32)
    (local $old i32)
    (local.set $old (i32.load (local.get 0)))
    (i32.store (local.get 0)
      (i32.sub (local.get $old) (local.get 1)))
    (local.get $old))
  (func (export "get") (param i64) (result i32)
    (i32.load (local.get 0))))
(assert_return (invoke "seed"))
(assert_return (invoke "rmw" (i64.const 0) (i32.const 41))
  (i32.const 7))
(assert_return (invoke "get" (i64.const 0)) (i32.const -34))
(assert_return (invoke "rmw" (i64.const 0) (i32.const -48))
  (i32.const -34))
(assert_return (invoke "get" (i64.const 0)) (i32.const 14))
(assert_return (invoke "rmw" (i64.const 65532) (i32.const 42))
  (i32.const 0))
(assert_return (invoke "get" (i64.const 65532)) (i32.const -42))
(assert_trap (invoke "rmw" (i64.const 65536) (i32.const 1))
  "out of bounds memory access")
(assert_trap (invoke "rmw" (i64.const -4) (i32.const 1))
  "out of bounds memory access")
