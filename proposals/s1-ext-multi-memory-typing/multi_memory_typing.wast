;; Multi-memory instruction typing probe: explicit memory indices
;; on load/store/size/grow. Rejected by strict Core-2.0 wasmtime;
;; accepted with only multi-memory enabled.
(module
  (memory $a 1)
  (memory $b 1 2)
  (func (export "run") (result i32)
    (i32.store $b (i32.const 0) (i32.const 41))
    (i32.add (i32.load $b (i32.const 0)) (memory.size $a)))
  (func (export "grow_b") (result i32)
    (memory.grow $b (i32.const 1))))
(assert_return (invoke "run") (i32.const 42))
(assert_return (invoke "grow_b") (i32.const 1))
(assert_invalid
  (module (memory 1)
    (func (result i32) (i32.load 1 (i32.const 0))))
  "unknown memory 1")
(assert_invalid
  (module (memory 1) (memory 1)
    (func (result i32) (memory.size 2)))
  "unknown memory 2")
