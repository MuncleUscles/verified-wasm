;; memory.size with an explicit memory index: each size
;; names its memory, which strict Core 2.0 rejects (it has at
;; most one memory and no indexed size) and the multi-memory
;; proposal alone accepts. Growing one memory leaves the other
;; memory's reported size framed out unchanged.
(module
  (memory $a (export "a") 1)
  (memory $b (export "b") 2 4)
  (func (export "size_a") (result i32) (memory.size $a))
  (func (export "size_b") (result i32) (memory.size $b))
  (func (export "grow_b") (param i32) (result i32)
    (memory.grow $b (local.get 0)))
  (func (export "load_b") (param i32) (result i32)
    (i32.load8_u $b (local.get 0))))
;; each index reports its own memory's page count
(assert_return (invoke "size_a") (i32.const 1))
(assert_return (invoke "size_b") (i32.const 2))
;; growing $b by one page returns its old size 2; the new
;; page is addressable in $b
(assert_return (invoke "grow_b" (i32.const 1)) (i32.const 2))
(assert_return (invoke "size_b") (i32.const 3))
(assert_return (invoke "load_b" (i32.const 196607)) (i32.const 0))
(assert_trap (invoke "load_b" (i32.const 196608))
  "out of bounds memory access")
;; frame law: $a still reports one page
(assert_return (invoke "size_a") (i32.const 1))
;; growing $b to its declared maximum of 4, then failing
(assert_return (invoke "grow_b" (i32.const 1)) (i32.const 3))
(assert_return (invoke "size_b") (i32.const 4))
(assert_return (invoke "grow_b" (i32.const 1)) (i32.const -1))
(assert_return (invoke "size_b") (i32.const 4))
(assert_return (invoke "size_a") (i32.const 1))
;; validation still bites under the proposal: an unknown
;; memory index is rejected
(assert_invalid
  (module (memory 1) (memory 1)
    (func (result i32) (memory.size 2)))
  "unknown memory")
