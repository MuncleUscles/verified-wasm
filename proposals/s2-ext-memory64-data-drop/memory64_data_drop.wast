;; data.drop run-time effect in a memory64 module: the
;; dropped segment becomes empty (a later memory.init from
;; it traps for any nonzero count and a second drop is a
;; no-op), while other segments keep their contents. The
;; memory is addressed with i64 offsets. Rejected by strict
;; Core-2.0 wasmtime; accepted with only memory64 enabled.
(module
  (memory i64 1)
  (data $seg "abcd")
  (data $seg2 "xy")
  (func (export "drop2") (data.drop $seg2))
  (func (export "init2") (param i64)
    (memory.init $seg2 (local.get 0) (i32.const 0)
      (i32.const 2)))
  (func (export "init1") (param i64)
    (memory.init $seg (local.get 0) (i32.const 0)
      (i32.const 4)))
  (func (export "load8") (param i64) (result i32)
    (i32.load8_u (local.get 0))))
(invoke "drop2")
(invoke "drop2")
(assert_trap (invoke "init2" (i64.const 0))
  "out of bounds memory access")
(invoke "init1" (i64.const 0))
(assert_return (invoke "load8" (i64.const 3)) (i32.const 100))
