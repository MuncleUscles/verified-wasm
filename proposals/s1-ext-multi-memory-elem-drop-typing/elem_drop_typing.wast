;; elem.drop typing beside several memories: the element
;; index must resolve and no operands are consumed.
;; Strict Core 2.0 rejects the second memory;
;; multi-memory alone accepts.
(module
  (memory $a 1)
  (memory $b 1)
  (table 2 funcref)
  (elem $seg (i32.const 0) func $f)
  (elem $seg2 declare func $f)
  (func $f (result i32) (i32.const 7))
  (func (export "drop2") (elem.drop $seg2))
  (func (export "call0") (result i32)
    (call_indirect (result i32) (i32.const 0))))
(invoke "drop2")
(assert_return (invoke "call0") (i32.const 7))
(assert_invalid
  (module (memory 1) (memory 1) (table 1 funcref)
    (elem (i32.const 0) func $g) (func $g)
    (func (elem.drop 2)))
  "unknown elem segment")
