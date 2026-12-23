;; Load/store with an explicit memory index: each access names
;; its memory, which strict Core 2.0 rejects (it has at most
;; one memory and no indexed accesses) and the multi-memory
;; proposal alone accepts. A store to one memory frames the
;; other out unchanged, and an access leaving the indexed
;; memory traps even when the other memory would have room.
(module
  (memory $a (export "a") 1)
  (memory $b (export "b") 1)
  (data (memory $a) (i32.const 0) "aaaa")
  (data (memory $b) (i32.const 0) "bbbb")
  (func (export "store_a") (param i32 i32)
    (i32.store8 $a (local.get 0) (local.get 1)))
  (func (export "store_b") (param i32 i32)
    (i32.store8 $b (local.get 0) (local.get 1)))
  (func (export "load_a") (param i32) (result i32)
    (i32.load8_u $a (local.get 0)))
  (func (export "load_b") (param i32) (result i32)
    (i32.load8_u $b (local.get 0)))
  (func (export "load_a32") (param i32) (result i32)
    (i32.load $a (local.get 0))))
;; both memories start with their own data
(assert_return (invoke "load_a" (i32.const 0)) (i32.const 97))
(assert_return (invoke "load_b" (i32.const 0)) (i32.const 98))
;; storing into $b leaves $a unchanged (frame law)
(invoke "store_b" (i32.const 0) (i32.const 90))
(assert_return (invoke "load_b" (i32.const 0)) (i32.const 90))
(assert_return (invoke "load_a" (i32.const 0)) (i32.const 97))
(assert_return (invoke "load_a" (i32.const 3)) (i32.const 97))
;; and storing into $a leaves $b unchanged
(invoke "store_a" (i32.const 3) (i32.const 89))
(assert_return (invoke "load_a" (i32.const 3)) (i32.const 89))
(assert_return (invoke "load_b" (i32.const 3)) (i32.const 98))
;; a four-byte load at the last fitting address succeeds
(assert_return (invoke "load_a32" (i32.const 65532)) (i32.const 0))
;; one byte further traps, as do accesses at the very end
(assert_trap (invoke "load_a32" (i32.const 65533))
  "out of bounds memory access")
(assert_trap (invoke "load_b" (i32.const 65536))
  "out of bounds memory access")
(assert_trap (invoke "store_a" (i32.const 65536) (i32.const 1))
  "out of bounds memory access")
;; validation still bites under the proposal: an unknown memory
;; index and an i64 address operand are both rejected
(assert_invalid
  (module (memory 1) (memory 1)
    (func (result i32) (i32.load8_u 2 (i32.const 0))))
  "unknown memory")
(assert_invalid
  (module (memory 1) (memory 1)
    (func (result i32) (i32.load8_u 0 (i64.const 0))))
  "type mismatch")
