;; memory.init on a one-byte-page memory: sixteen pages are
;; sixteen bytes, so the destination range is checked
;; against 16, not 16 * 65536, while the source range is
;; checked against the four-byte passive segment.
(module
  (memory 16 (pagesize 1))
  (data $seg "abcd")
  (func (export "size") (result i32) memory.size)
  (func (export "grow") (param i32) (result i32)
    (memory.grow (local.get 0)))
  (func (export "init") (param i32 i32 i32)
    (memory.init $seg (local.get 0) (local.get 1) (local.get 2)))
  (func (export "get") (param i32) (result i32)
    (i32.load8_u (local.get 0))))
(assert_return (invoke "size") (i32.const 16))
;; init flush to the sixteen-byte capacity
(invoke "init" (i32.const 12) (i32.const 0) (i32.const 4))
(assert_return (invoke "get" (i32.const 12)) (i32.const 97))
(assert_return (invoke "get" (i32.const 15)) (i32.const 100))
;; one byte further traps despite fitting a Core memory
(assert_trap (invoke "init" (i32.const 13) (i32.const 0)
  (i32.const 4)) "out of bounds memory access")
;; the segment bound traps independently
(assert_trap (invoke "init" (i32.const 0) (i32.const 1)
  (i32.const 4)) "out of bounds memory access")
;; zero length flush at both ends succeeds, past end traps
(invoke "init" (i32.const 16) (i32.const 4) (i32.const 0))
(assert_trap (invoke "init" (i32.const 17) (i32.const 4)
  (i32.const 0)) "out of bounds memory access")
;; growth by four one-byte pages moves capacity to 20
(assert_return (invoke "grow" (i32.const 4)) (i32.const 16))
(assert_return (invoke "size") (i32.const 20))
(invoke "init" (i32.const 16) (i32.const 0) (i32.const 4))
(assert_return (invoke "get" (i32.const 19)) (i32.const 100))
(assert_trap (invoke "init" (i32.const 17) (i32.const 0)
  (i32.const 4)) "out of bounds memory access")
