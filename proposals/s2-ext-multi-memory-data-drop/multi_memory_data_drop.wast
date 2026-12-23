;; data.drop run-time effect beside several memories: the
;; dropped segment becomes empty (a later memory.init from
;; it traps for any nonzero count and a second drop is a
;; no-op), while other segments keep their contents.
(module
  (memory $a 1)
  (memory $b 1)
  (data $seg "abcd")
  (data $seg2 "xy")
  (func (export "drop2") (data.drop $seg2))
  (func (export "init_b2") (param i32)
    (memory.init $b $seg2 (local.get 0) (i32.const 0)
      (i32.const 2)))
  (func (export "init_b") (param i32)
    (memory.init $b $seg (local.get 0) (i32.const 0)
      (i32.const 4)))
  (func (export "load_b") (param i32) (result i32)
    (i32.load8_u $b (local.get 0))))
(invoke "drop2")
(invoke "drop2")
(assert_trap (invoke "init_b2" (i32.const 0))
  "out of bounds memory access")
(invoke "init_b" (i32.const 0))
(assert_return (invoke "load_b" (i32.const 3)) (i32.const 100))
