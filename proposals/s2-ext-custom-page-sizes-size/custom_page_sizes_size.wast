;; memory.size in declared page units: a one-byte-page memory
;; reports its exact byte length, where a Core memory reports
;; whole 65536-byte pages. Strict Core 2.0 rejects the pagesize
;; declaration outright; the custom-page-sizes proposal alone
;; accepts it. Growing a one-byte-page memory by 2 grows its
;; reported size by exactly 2 bytes, and its last byte is
;; addressable while the byte past the end traps.
(module
  (memory (export "mem") 3 10 (pagesize 1))
  (func (export "size") (result i32) (memory.size))
  (func (export "grow") (param i32) (result i32)
    (memory.grow (local.get 0)))
  (func (export "load") (param i32) (result i32)
    (i32.load8_u (local.get 0)))
  (func (export "store") (param i32 i32)
    (i32.store8 (local.get 0) (local.get 1))))
;; three one-byte pages: size is the byte length, 3
(assert_return (invoke "size") (i32.const 3))
(invoke "store" (i32.const 2) (i32.const 77))
(assert_return (invoke "load" (i32.const 2)) (i32.const 77))
(assert_trap (invoke "load" (i32.const 3))
  "out of bounds memory access")
;; grow by 2 bytes returns the old size 3; new size is 5
(assert_return (invoke "grow" (i32.const 2)) (i32.const 3))
(assert_return (invoke "size") (i32.const 5))
(assert_return (invoke "load" (i32.const 4)) (i32.const 0))
(invoke "store" (i32.const 4) (i32.const 78))
(assert_return (invoke "load" (i32.const 4)) (i32.const 78))
;; growing past the declared maximum of 10 fails with -1 and
;; leaves the size unchanged
(assert_return (invoke "grow" (i32.const 6)) (i32.const -1))
(assert_return (invoke "size") (i32.const 5))
(assert_return (invoke "grow" (i32.const 5)) (i32.const 5))
(assert_return (invoke "size") (i32.const 10))
;; validation still bites under the proposal: inverted limits
;; stay invalid at one-byte pages
(assert_invalid
  (module (memory 3 2 (pagesize 1)))
  "size minimum must not be greater than maximum")
