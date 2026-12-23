;; elem.drop beside a one-byte-page custom-page memory:
;; the dropped element segment becomes empty (a later
;; table.init from it traps for any nonzero count and a
;; second drop is a no-op), while other segments keep
;; their contents. Rejected by strict Core-2.0 wasmtime;
;; accepted with only custom-page-sizes enabled.
(module
  (memory 16 (pagesize 1))
  (table $t 10 funcref)
  (func $f)
  (elem $seg func $f $f $f $f)
  (elem $seg2 func $f $f)
  (func (export "drop2") (elem.drop $seg2))
  (func (export "init2")
    (table.init $t $seg2 (i32.const 0) (i32.const 0)
      (i32.const 2)))
  (func (export "init1")
    (table.init $t $seg (i32.const 0) (i32.const 0)
      (i32.const 4))))
(invoke "drop2")
(invoke "drop2")
(assert_trap (invoke "init2")
  "out of bounds table access")
(invoke "init1")
