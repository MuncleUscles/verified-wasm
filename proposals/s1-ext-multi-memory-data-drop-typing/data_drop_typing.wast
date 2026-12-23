;; data.drop typing beside several memories: the data
;; index must resolve and no operands are consumed.
;; Strict Core 2.0 rejects the second memory;
;; multi-memory alone accepts.
(module
  (memory $a 1)
  (memory $b 1)
  (data $seg "abcd")
  (data $seg2 "xy")
  (func (export "drop2") (data.drop $seg2))
  (func (export "init_b") (param i32)
    (memory.init $b $seg (local.get 0) (i32.const 0)
      (i32.const 4)))
  (func (export "load_b") (param i32) (result i32)
    (i32.load8_u $b (local.get 0))))
(invoke "drop2")
(invoke "init_b" (i32.const 0))
(assert_return (invoke "load_b" (i32.const 3)) (i32.const 100))
(assert_invalid
  (module (memory 1) (memory 1) (data $s "x")
    (func (data.drop 2)))
  "unknown data segment")
