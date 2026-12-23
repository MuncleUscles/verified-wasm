;; Scalar loads/stores on a one-byte-page memory: sixteen pages
;; are sixteen bytes, so a four-byte access at 12 ends flush at
;; the capacity and at 13 traps, where a Core memory of sixteen
;; pages would admit both.
(module
  (memory 16 (pagesize 1))
  (func (export "size") (result i32) memory.size)
  (func (export "grow") (param i32) (result i32)
    (memory.grow (local.get 0)))
  (func (export "put32") (param i32 i32)
    (i32.store (local.get 0) (local.get 1)))
  (func (export "get32") (param i32) (result i32)
    (i32.load (local.get 0)))
  (func (export "get8") (param i32) (result i32)
    (i32.load8_u (local.get 0)))
  (func (export "put8") (param i32 i32)
    (i32.store8 (local.get 0) (local.get 1))))
(assert_return (invoke "size") (i32.const 16))
(assert_return (invoke "put32" (i32.const 12) (i32.const 0x0badf00d)))
(assert_return (invoke "get32" (i32.const 12)) (i32.const 0x0badf00d))
(assert_return (invoke "get8" (i32.const 15)) (i32.const 0x0b))
(assert_trap (invoke "get32" (i32.const 13)) "out of bounds memory access")
(assert_trap (invoke "put32" (i32.const 13) (i32.const 0))
  "out of bounds memory access")
(assert_trap (invoke "get8" (i32.const 16)) "out of bounds memory access")
(assert_trap (invoke "put8" (i32.const 16) (i32.const 1))
  "out of bounds memory access")
;; Growth by four one-byte pages moves the capacity to 20 and
;; the previously trapping access now fits exactly.
(assert_return (invoke "grow" (i32.const 4)) (i32.const 16))
(assert_return (invoke "size") (i32.const 20))
(assert_return (invoke "put32" (i32.const 16) (i32.const 0x12345678)))
(assert_return (invoke "get32" (i32.const 16)) (i32.const 0x12345678))
(assert_trap (invoke "get32" (i32.const 17)) "out of bounds memory access")
