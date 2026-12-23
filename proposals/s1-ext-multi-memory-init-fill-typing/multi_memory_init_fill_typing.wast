;; Indexed memory.init/memory.fill typing: both indices
;; must resolve and the operands are [i32 i32 i32] even for
;; the second memory. Strict Core 2.0 rejects the second
;; memory and indexed forms; multi-memory alone accepts.
(module
  (memory $a 1)
  (memory $b 2)
  (data $seg "abcd")
  (func (export "init_b") (param i32 i32 i32)
    (memory.init $b $seg
      (local.get 0) (local.get 1) (local.get 2)))
  (func (export "fill_b") (param i32 i32 i32)
    (memory.fill $b (local.get 0) (local.get 1) (local.get 2)))
  (func (export "load_b") (param i32) (result i32)
    (i32.load8_u $b (local.get 0))))
(invoke "init_b" (i32.const 131068) (i32.const 0) (i32.const 4))
(assert_return (invoke "load_b" (i32.const 131071)) (i32.const 100))
(invoke "fill_b" (i32.const 0) (i32.const 0x5a) (i32.const 4))
(assert_return (invoke "load_b" (i32.const 3)) (i32.const 0x5a))
;; an i64 length operand is a type mismatch
(assert_invalid
  (module (memory 1) (memory 1) (data $s "x")
    (func (memory.fill 1 (i32.const 0) (i32.const 0)
      (i64.const 0))))
  "type mismatch")
;; unknown memory and unknown data indices are rejected
(assert_invalid
  (module (memory 1) (memory 1) (data $s "x")
    (func (memory.init 2 $s (i32.const 0) (i32.const 0)
      (i32.const 0))))
  "unknown memory")
(assert_invalid
  (module (memory 1) (memory 1) (data $s "x")
    (func (memory.init 1 3 (i32.const 0) (i32.const 0)
      (i32.const 0))))
  "unknown data segment")
