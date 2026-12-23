;; elem.drop run-time effect in a memory64 module: the
;; dropped element segment becomes empty (a later table.init
;; from it traps for any nonzero count and a second drop is
;; a no-op), while other segments keep their contents.
;; Rejected by strict Core-2.0 wasmtime; accepted with only
;; memory64 enabled.
(module
  (memory i64 1)
  (table $t 10 funcref)
  (func $f)
  (elem $seg func $f $f $f $f)
  (elem $seg2 func $f $f)
  (func (export "drop2") (elem.drop $seg2))
  (func (export "init2") (param i32)
    (table.init $t $seg2 (local.get 0) (i32.const 0)
      (i32.const 2)))
  (func (export "init1") (param i32)
    (table.init $t $seg (local.get 0) (i32.const 0)
      (i32.const 4)))
  (func (export "size") (result i64) (memory.size)))
(invoke "drop2")
(invoke "drop2")
(assert_trap (invoke "init2" (i32.const 0))
  "out of bounds table access")
(invoke "init1" (i32.const 0))
(assert_return (invoke "size") (i64.const 1))
