;; Multi-memory atomic-bounds probe: the contract bounds a
;; naturally aligned atomic access inside the selected memory
;; alone. The oracle enables only multi-memory, under which
;; atomic instructions (threads) do not parse, so this probe
;; exercises the same selected-memory boundary with plain
;; aligned i64 load/store: an eight-byte access flush at the
;; end of the two-page second memory succeeds, the identical
;; access in the one-page first memory traps, and the first
;; memory is never disturbed. Rejected by strict Core-2.0
;; wasmtime; accepted with only multi-memory enabled.
(module
  (memory $a 1)
  (memory $b 2)
  (func (export "put_b") (param i32 i64)
    (i64.store $b (local.get 0) (local.get 1)))
  (func (export "get_b") (param i32) (result i64)
    (i64.load $b (local.get 0)))
  (func (export "get_a") (param i32) (result i64)
    (i64.load $a (local.get 0))))
(assert_return (invoke "put_b" (i32.const 131064) (i64.const 42)))
(assert_return (invoke "get_b" (i32.const 131064)) (i64.const 42))
(assert_return (invoke "get_a" (i32.const 0)) (i64.const 0))
(assert_trap (invoke "get_a" (i32.const 131064))
  "out of bounds memory access")
(assert_trap (invoke "get_b" (i32.const 131072))
  "out of bounds memory access")
;; validation still bites under the proposal: an unknown
;; memory index is rejected
(assert_invalid
  (module (memory 1) (memory 1)
    (func (result i64) (i64.load 2 (i32.const 0))))
  "unknown memory")
