;; Indexed memory.grow / memory.size validation with two memories:
;; rejected by strict Core 2.0, accepted with only the multi-memory
;; proposal enabled. Each index names its own memory, growth of one
;; leaves the other unchanged, and an unknown index is invalid.
(module
  (memory 1 2)
  (memory 2 3)
  (func (export "size_a") (result i32) memory.size 0)
  (func (export "size_b") (result i32) memory.size 1)
  (func (export "grow_a") (param i32) (result i32)
    local.get 0 memory.grow 0)
  (func (export "grow_b") (param i32) (result i32)
    local.get 0 memory.grow 1))

(assert_return (invoke "size_a") (i32.const 1))
(assert_return (invoke "size_b") (i32.const 2))
(assert_return (invoke "grow_b" (i32.const 1)) (i32.const 2))
(assert_return (invoke "size_b") (i32.const 3))
(assert_return (invoke "size_a") (i32.const 1))
(assert_return (invoke "grow_b" (i32.const 1)) (i32.const -1))
(assert_return (invoke "size_b") (i32.const 3))
(assert_return (invoke "grow_a" (i32.const 1)) (i32.const 1))
(assert_return (invoke "size_a") (i32.const 2))
(assert_return (invoke "grow_a" (i32.const 1)) (i32.const -1))
;; Three memories validate as well; there is no count cap, and the
;; third index resolves for both size and grow.
(module
  (memory 1)
  (memory 1)
  (memory 1 2)
  (func (export "size_c") (result i32) memory.size 2)
  (func (export "grow_c") (param i32) (result i32)
    local.get 0 memory.grow 2))
(assert_return (invoke "size_c") (i32.const 1))
(assert_return (invoke "grow_c" (i32.const 1)) (i32.const 1))
(assert_return (invoke "size_c") (i32.const 2))
;; But an index naming no declared memory is still invalid for
;; both instructions.
(assert_invalid
  (module (memory 1) (memory 1)
    (func (param i32) (result i32) local.get 0 memory.grow 2))
  "unknown memory")
(assert_invalid
  (module (memory 1) (memory 1)
    (func (result i32) memory.size 2))
  "unknown memory")
