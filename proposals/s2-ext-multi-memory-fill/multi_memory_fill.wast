;; Filling the second of two memories by index: rejected by
;; strict Core 2.0, accepted with only the multi-memory
;; proposal enabled.
(module
  (memory 1)
  (memory 1)
  (func (export "fill1") (param i32 i32 i32)
    local.get 0 local.get 1 local.get 2 memory.fill 1)
  (func (export "load1") (param i32) (result i32)
    local.get 0 i32.load8_u 1)
  (func (export "load0") (param i32) (result i32)
    local.get 0 i32.load8_u 0))
(assert_return (invoke "fill1" (i32.const 10) (i32.const 65) (i32.const 4)))
(assert_return (invoke "load1" (i32.const 10)) (i32.const 65))
(assert_return (invoke "load1" (i32.const 13)) (i32.const 65))
(assert_return (invoke "load1" (i32.const 14)) (i32.const 0))
(assert_return (invoke "load0" (i32.const 10)) (i32.const 0))
(assert_trap (invoke "fill1" (i32.const 65533) (i32.const 66) (i32.const 4))
  "out of bounds memory access")
