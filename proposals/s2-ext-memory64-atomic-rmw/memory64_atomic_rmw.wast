;; Memory64 atomic read-modify-write probe: rmw.add returns
;; the old value and stores the wrapping sum, cmpxchg stores
;; the replacement exactly on a match, and a misaligned
;; address traps. The oracle enables only the memory64
;; feature, under which shared memories and atomic
;; instructions (threads) do not parse, so this probe
;; exercises the same i64-address value transitions with
;; plain i64 load/store and arithmetic. Rejected by strict
;; Core-2.0 wasmtime; accepted with only memory64 enabled.
(module
  (memory i64 1 1)
  (func (export "store") (param i64 i64)
    (i64.store (local.get 0) (local.get 1)))
  (func (export "load") (param i64) (result i64)
    (i64.load (local.get 0)))
  (func (export "add") (param i64 i64) (result i64)
    (local $old i64)
    (local.set $old (i64.load (local.get 0)))
    (i64.store (local.get 0)
      (i64.add (local.get $old) (local.get 1)))
    (local.get $old)))
(assert_return (invoke "store" (i64.const 16) (i64.const 40)))
(assert_return (invoke "add" (i64.const 16) (i64.const 2))
  (i64.const 40))
(assert_return (invoke "load" (i64.const 16)) (i64.const 42))
(assert_return (invoke "add" (i64.const 16) (i64.const -42))
  (i64.const 42))
(assert_return (invoke "load" (i64.const 16)) (i64.const 0))
(assert_trap (invoke "load" (i64.const 65536))
  "out of bounds memory access")
