;; Atomic rmw.sub naming the second of two memories by
;; index: it returns the old cell, leaves old - delta
;; (wrapping modulo 2^32), the first memory is unchanged,
;; and a cell past the end traps. The oracle enables only
;; multi-memory, under which shared memories and atomic
;; instructions (threads) do not parse, so this probe
;; exercises the same indexed read-modify-write transition
;; with plain i32 load/store and arithmetic. Rejected by
;; strict Core 2.0; accepted with only multi-memory enabled.
(module
  (memory $m0 1 1)
  (memory $m1 1 1)
  (func (export "seed")
    (i32.store $m0 (i32.const 0) (i32.const 99))
    (i32.store $m1 (i32.const 0) (i32.const 7)))
  (func (export "rmw1") (param i32 i32) (result i32)
    (local $old i32)
    (local.set $old (i32.load $m1 (local.get 0)))
    (i32.store $m1 (local.get 0)
      (i32.sub (local.get $old) (local.get 1)))
    (local.get $old))
  (func (export "get0") (param i32) (result i32)
    (i32.load $m0 (local.get 0)))
  (func (export "get1") (param i32) (result i32)
    (i32.load $m1 (local.get 0))))
(assert_return (invoke "seed"))
(assert_return (invoke "rmw1" (i32.const 0) (i32.const 41))
  (i32.const 7))
(assert_return (invoke "get1" (i32.const 0)) (i32.const -34))
(assert_return (invoke "get0" (i32.const 0)) (i32.const 99))
(assert_return (invoke "rmw1" (i32.const 0) (i32.const -48))
  (i32.const -34))
(assert_return (invoke "get1" (i32.const 0)) (i32.const 14))
(assert_return (invoke "rmw1" (i32.const 65532) (i32.const 42))
  (i32.const 0))
(assert_return (invoke "get1" (i32.const 65532)) (i32.const -42))
(assert_trap (invoke "rmw1" (i32.const 65536) (i32.const 1))
  "out of bounds memory access")
