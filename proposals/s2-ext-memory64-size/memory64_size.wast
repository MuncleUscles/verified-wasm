;; A 64-bit memory reporting its size as an i64 page count:
;; rejected by strict Core 2.0, accepted with only the
;; memory64 proposal enabled.
(module
  (memory i64 1 4)
  (func (export "size") (result i64) memory.size)
  (func (export "grow") (param i64) (result i64)
    local.get 0 memory.grow))
(assert_return (invoke "size") (i64.const 1))
(assert_return (invoke "grow" (i64.const 2)) (i64.const 1))
(assert_return (invoke "size") (i64.const 3))
(assert_return (invoke "grow" (i64.const 1)) (i64.const 3))
(assert_return (invoke "size") (i64.const 4))
