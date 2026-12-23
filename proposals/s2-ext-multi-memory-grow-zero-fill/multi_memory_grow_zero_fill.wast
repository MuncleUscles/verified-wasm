;; Growing the second of two memories by index: the new page
;; reads as zero, the first memory is unchanged, and a grow
;; past the declared maximum returns -1 leaving the size
;; unchanged. Rejected by strict Core 2.0, accepted with only
;; the multi-memory proposal enabled.
(module
  (memory $m0 1 1)
  (memory $m1 1 2)
  (func (export "seed")
    (i32.store8 $m0 (i32.const 10) (i32.const 66))
    (i32.store8 $m1 (i32.const 10) (i32.const 65)))
  (func (export "grow1") (param i32) (result i32)
    (memory.grow $m1 (local.get 0)))
  (func (export "size1") (result i32) (memory.size $m1))
  (func (export "load0") (param i32) (result i32)
    (i32.load8_u $m0 (local.get 0)))
  (func (export "load1") (param i32) (result i32)
    (i32.load8_u $m1 (local.get 0))))
(assert_return (invoke "seed"))
(assert_return (invoke "grow1" (i32.const 1)) (i32.const 1))
(assert_return (invoke "size1") (i32.const 2))
(assert_return (invoke "load1" (i32.const 65536)) (i32.const 0))
(assert_return (invoke "load1" (i32.const 131071)) (i32.const 0))
(assert_return (invoke "load1" (i32.const 10)) (i32.const 65))
(assert_return (invoke "load0" (i32.const 10)) (i32.const 66))
(assert_trap (invoke "load1" (i32.const 131072))
  "out of bounds memory access")
(assert_return (invoke "grow1" (i32.const 1)) (i32.const -1))
(assert_return (invoke "size1") (i32.const 2))
(assert_return (invoke "load1" (i32.const 10)) (i32.const 65))
