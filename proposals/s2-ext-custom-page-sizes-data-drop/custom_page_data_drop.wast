;; data.drop on a one-byte-page custom-page memory: the
;; dropped segment becomes empty (a later memory.init from
;; it traps for any nonzero count and a second drop is a
;; no-op), while other segments keep their contents.
;; Rejected by strict Core-2.0 wasmtime; accepted with only
;; custom-page-sizes enabled.
(module
  (memory 16 (pagesize 1))
  (data $seg "abcd")
  (data $seg2 "xy")
  (func (export "drop2") (data.drop $seg2))
  (func (export "init2")
    (memory.init $seg2 (i32.const 0) (i32.const 0)
      (i32.const 2)))
  (func (export "init1")
    (memory.init $seg (i32.const 0) (i32.const 0)
      (i32.const 4)))
  (func (export "load8") (result i32)
    (i32.load8_u (i32.const 3))))
(invoke "drop2")
(invoke "drop2")
(assert_trap (invoke "init2")
  "out of bounds memory access")
(invoke "init1")
(assert_return (invoke "load8") (i32.const 100))
