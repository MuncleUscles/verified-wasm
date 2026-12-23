;; Two memories in one module: rejected by strict Core 2.0, accepted
;; with only the multi-memory proposal enabled. Sizes, growth, data
;; segments, fill and copy all address memories by explicit index,
;; and the two memories stay isolated from each other.
(module
  (memory 1 2)
  (memory 2 3)
  (export "mem_a" (memory 0))
  (export "mem_b" (memory 1))
  (data (memory 1) (i32.const 8) "abcd")
  (func (export "size_a") (result i32) memory.size 0)
  (func (export "size_b") (result i32) memory.size 1)
  (func (export "grow_a") (param i32) (result i32)
    local.get 0 memory.grow 0)
  (func (export "grow_b") (param i32) (result i32)
    local.get 0 memory.grow 1)
  (func (export "put_a") (param i32 i32)
    local.get 0 local.get 1 i32.store8)
  (func (export "get_a") (param i32) (result i32)
    local.get 0 i32.load8_u)
  (func (export "fill_b") (param i32 i32 i32)
    local.get 0 local.get 1 local.get 2 memory.fill 1)
  (func (export "copy_b_to_a") (param i32 i32 i32)
    local.get 0 local.get 1 local.get 2 memory.copy 0 1))
(assert_return (invoke "size_a") (i32.const 1))
(assert_return (invoke "size_b") (i32.const 2))
;; The active data segment landed in memory 1 only.
(assert_return (invoke "copy_b_to_a" (i32.const 32) (i32.const 8) (i32.const 4)))
(assert_return (invoke "get_a" (i32.const 32)) (i32.const 97))
(assert_return (invoke "get_a" (i32.const 33)) (i32.const 98))
(assert_return (invoke "get_a" (i32.const 34)) (i32.const 99))
(assert_return (invoke "get_a" (i32.const 35)) (i32.const 100))
;; Writing memory 0 does not disturb memory 1, and vice versa.
(assert_return (invoke "put_a" (i32.const 32) (i32.const 7)))
(assert_return (invoke "get_a" (i32.const 32)) (i32.const 7))
(assert_return (invoke "copy_b_to_a" (i32.const 40) (i32.const 8) (i32.const 1)))
(assert_return (invoke "get_a" (i32.const 40)) (i32.const 97))
(assert_return (invoke "fill_b" (i32.const 16) (i32.const 171) (i32.const 4)))
(assert_return (invoke "get_a" (i32.const 16)) (i32.const 0))
(assert_return (invoke "copy_b_to_a" (i32.const 48) (i32.const 16) (i32.const 4)))
(assert_return (invoke "get_a" (i32.const 48)) (i32.const 171))
(assert_return (invoke "get_a" (i32.const 51)) (i32.const 171))
(assert_return (invoke "get_a" (i32.const 52)) (i32.const 0))
;; Growth is per memory and respects each declared maximum.
(assert_return (invoke "grow_b" (i32.const 1)) (i32.const 2))
(assert_return (invoke "size_b") (i32.const 3))
(assert_return (invoke "size_a") (i32.const 1))
(assert_return (invoke "grow_b" (i32.const 1)) (i32.const -1))
(assert_return (invoke "size_b") (i32.const 3))
(assert_return (invoke "grow_a" (i32.const 1)) (i32.const 1))
(assert_return (invoke "size_a") (i32.const 2))
(assert_return (invoke "grow_a" (i32.const 1)) (i32.const -1))
;; Three memories validate as well; there is no count cap.
(module
  (memory 1)
  (memory 1)
  (memory 1)
  (func (export "size_c") (result i32) memory.size 2))
(assert_return (invoke "size_c") (i32.const 1))
;; But the remaining validation checks still bite: an export naming
;; a memory that does not exist, inverted limits on the second
;; memory, and a size query for an unknown memory index.
(assert_invalid
  (module (memory 1) (memory 1) (export "x" (memory 2)))
  "unknown memory")
(assert_invalid
  (module (memory 1) (memory 2 1))
  "size minimum must not be greater than maximum")
(assert_invalid
  (module (memory 1) (memory 1)
    (func (result i32) memory.size 5))
  "unknown memory")
