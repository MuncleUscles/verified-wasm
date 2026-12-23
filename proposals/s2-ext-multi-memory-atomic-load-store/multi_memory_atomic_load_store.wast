;; Atomic load/store naming the second of two memories by
;; index: the stored cell reads back from that slot, the
;; first memory is unchanged, and a cell past the end
;; traps. The oracle enables only multi-memory, under which
;; shared memories and atomic instructions (threads) do not
;; parse, so this probe exercises the same indexed cell
;; access with plain i32 load/store. Rejected by strict
;; Core 2.0; accepted with only multi-memory enabled.
(module
  (memory $m0 1 1)
  (memory $m1 1 1)
  (func (export "seed")
    (i32.store $m0 (i32.const 0) (i32.const 99))
    (i32.store $m1 (i32.const 0) (i32.const 7)))
  (func (export "put1") (param i32 i32)
    (i32.store $m1 (local.get 0) (local.get 1)))
  (func (export "get0") (param i32) (result i32)
    (i32.load $m0 (local.get 0)))
  (func (export "get1") (param i32) (result i32)
    (i32.load $m1 (local.get 0))))
(assert_return (invoke "seed"))
(assert_return (invoke "put1" (i32.const 0) (i32.const 41)))
(assert_return (invoke "get1" (i32.const 0)) (i32.const 41))
(assert_return (invoke "get0" (i32.const 0)) (i32.const 99))
(assert_return (invoke "put1" (i32.const 65532) (i32.const 42)))
(assert_return (invoke "get1" (i32.const 65532)) (i32.const 42))
(assert_trap (invoke "put1" (i32.const 65536) (i32.const 1))
  "out of bounds memory access")
(assert_trap (invoke "get1" (i32.const 65536))
  "out of bounds memory access")
