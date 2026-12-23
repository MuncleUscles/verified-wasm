;; Two-index memory.copy typing: both indices must resolve
;; and the operands are [i32 i32 i32]. Strict Core 2.0
;; rejects the second memory; multi-memory alone accepts.
(module
  (memory $a 1)
  (memory $b 1)
  (func (export "fill_b") (param i32 i32 i32)
    (memory.fill $b (local.get 0) (local.get 1) (local.get 2)))
  (func (export "copy_ba") (param i32 i32 i32)
    (memory.copy $a $b
      (local.get 0) (local.get 1) (local.get 2)))
  (func (export "load_a") (param i32) (result i32)
    (i32.load8_u $a (local.get 0))))
(invoke "fill_b" (i32.const 10) (i32.const 0x5a) (i32.const 4))
(invoke "copy_ba" (i32.const 20) (i32.const 10) (i32.const 4))
(assert_return (invoke "load_a" (i32.const 23)) (i32.const 0x5a))
;; an i64 length operand is a type mismatch
(assert_invalid
  (module (memory 1) (memory 1)
    (func (memory.copy 0 1 (i32.const 0) (i32.const 0)
      (i64.const 0))))
  "type mismatch")
;; unknown destination and source indices are rejected
(assert_invalid
  (module (memory 1) (memory 1)
    (func (memory.copy 2 1 (i32.const 0) (i32.const 0)
      (i32.const 0))))
  "unknown memory")
(assert_invalid
  (module (memory 1) (memory 1)
    (func (memory.copy 0 2 (i32.const 0) (i32.const 0)
      (i32.const 0))))
  "unknown memory")
