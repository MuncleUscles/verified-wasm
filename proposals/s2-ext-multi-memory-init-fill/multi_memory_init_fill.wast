;; memory.init and memory.fill with an explicit memory index:
;; the range is checked against the selected memory. Memory
;; $a has one page, memory $b has two, so an init ending at
;; 131072 fits $b and would trap in $a. Strict Core 2.0
;; rejects the second memory and the indexed instructions;
;; the multi-memory proposal alone accepts them.
(module
  (memory $a 1)
  (memory $b 2)
  (data $seg "abcd")
  (func (export "init_b") (param i32 i32 i32)
    (memory.init $b $seg
      (local.get 0) (local.get 1) (local.get 2)))
  (func (export "fill_b") (param i32 i32 i32)
    (memory.fill $b (local.get 0) (local.get 1) (local.get 2)))
  (func (export "load_a") (param i32) (result i32)
    (i32.load8_u $a (local.get 0)))
  (func (export "load_b") (param i32) (result i32)
    (i32.load8_u $b (local.get 0)))
  (func (export "size_a") (result i32) (memory.size $a))
  (func (export "size_b") (result i32) (memory.size $b)))
(assert_return (invoke "size_a") (i32.const 1))
(assert_return (invoke "size_b") (i32.const 2))
;; init into the second page of $b, past $a's whole capacity
(invoke "init_b" (i32.const 131068) (i32.const 0) (i32.const 4))
(assert_return (invoke "load_b" (i32.const 131068)) (i32.const 97))
(assert_return (invoke "load_b" (i32.const 131071)) (i32.const 100))
;; memory $a is untouched by the indexed init
(assert_return (invoke "load_a" (i32.const 0)) (i32.const 0))
;; fill the last four bytes of $b
(invoke "fill_b" (i32.const 131068) (i32.const 0x5a) (i32.const 4))
(assert_return (invoke "load_b" (i32.const 131071)) (i32.const 0x5a))
;; zero-length init flush at both ends succeeds
(invoke "init_b" (i32.const 131072) (i32.const 4) (i32.const 0))
;; one past the selected memory end traps, even at zero length
(assert_trap (invoke "init_b" (i32.const 131073) (i32.const 4)
  (i32.const 0)) "out of bounds memory access")
;; the segment bound traps independently
(assert_trap (invoke "init_b" (i32.const 0) (i32.const 1)
  (i32.const 4)) "out of bounds memory access")
(assert_trap (invoke "fill_b" (i32.const 131069) (i32.const 1)
  (i32.const 4)) "out of bounds memory access")
;; validation still bites: unknown memory index rejected
(assert_invalid
  (module (memory 1) (memory 1) (data $s "x")
    (func (memory.init 2 $s (i32.const 0) (i32.const 0)
      (i32.const 0))))
  "unknown memory")
