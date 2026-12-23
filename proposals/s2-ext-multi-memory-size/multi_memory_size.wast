;; memory.size with an explicit index reports that memory's own
;; page count among several declared memories; growing one
;; memory changes only its own reported size.
(module
  (memory 1)
  (memory 2)
  (memory 3)
  (func (export "size0") (result i32) (memory.size 0))
  (func (export "size1") (result i32) (memory.size 1))
  (func (export "size2") (result i32) (memory.size 2))
  (func (export "grow1") (param i32) (result i32)
    (memory.grow 1 (local.get 0))))
(assert_return (invoke "size0") (i32.const 1))
(assert_return (invoke "size1") (i32.const 2))
(assert_return (invoke "size2") (i32.const 3))
(assert_return (invoke "grow1" (i32.const 4)) (i32.const 2))
(assert_return (invoke "size0") (i32.const 1))
(assert_return (invoke "size1") (i32.const 6))
(assert_return (invoke "size2") (i32.const 3))
