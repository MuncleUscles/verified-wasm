;; Load/store execution on a one-byte-page memory: three
;; pages are three addressable bytes, so the last byte loads
;; and stores and the byte past the end traps, where a Core
;; memory of three pages would have room. Strict Core 2.0
;; rejects the pagesize declaration outright; the
;; custom-page-sizes proposal alone accepts it.
(module
  (memory (export "mem") 3 10 (pagesize 1))
  (data (i32.const 0) "abc")
  (func (export "size") (result i32) (memory.size))
  (func (export "grow") (param i32) (result i32)
    (memory.grow (local.get 0)))
  (func (export "load") (param i32) (result i32)
    (i32.load8_u (local.get 0)))
  (func (export "load32") (param i32) (result i32)
    (i32.load (local.get 0)))
  (func (export "store") (param i32 i32)
    (i32.store8 (local.get 0) (local.get 1))))
;; three one-byte pages hold exactly "abc"
(assert_return (invoke "size") (i32.const 3))
(assert_return (invoke "load" (i32.const 0)) (i32.const 97))
(assert_return (invoke "load" (i32.const 2)) (i32.const 99))
(assert_trap (invoke "load" (i32.const 3))
  "out of bounds memory access")
;; a four-byte load does not fit in three bytes at any address
(assert_trap (invoke "load32" (i32.const 0))
  "out of bounds memory access")
;; storing the last byte leaves the earlier bytes unchanged
(invoke "store" (i32.const 2) (i32.const 122))
(assert_return (invoke "load" (i32.const 2)) (i32.const 122))
(assert_return (invoke "load" (i32.const 0)) (i32.const 97))
(assert_trap (invoke "store" (i32.const 3) (i32.const 1))
  "out of bounds memory access")
;; grow by 2 bytes: the previously trapping store now fits,
;; and a four-byte load at address 1 fits flush with the end
(assert_return (invoke "grow" (i32.const 2)) (i32.const 3))
(assert_return (invoke "size") (i32.const 5))
(invoke "store" (i32.const 4) (i32.const 101))
(assert_return (invoke "load" (i32.const 4)) (i32.const 101))
(assert_return (invoke "load32" (i32.const 1))
  (i32.const 0x65007a62))
(assert_trap (invoke "load32" (i32.const 2))
  "out of bounds memory access")
;; validation still bites under the proposal: inverted limits
;; stay invalid at one-byte pages
(assert_invalid
  (module (memory 3 2 (pagesize 1)))
  "size minimum must not be greater than maximum")
