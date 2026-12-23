;; Memory64 atomic-bounds probe: the contract bounds a naturally
;; aligned atomic access inside pages * 65536 bytes. The oracle
;; enables only the memory64 feature, under which shared memories
;; and atomic instructions (threads) do not parse, so this probe
;; exercises the same 64-bit capacity boundary with plain i64
;; load/store: an eight-byte access flush at the end of the single
;; i64 page succeeds and one starting past it traps. Rejected by
;; strict Core-2.0 wasmtime; accepted with only memory64 enabled.
(module
  (memory i64 1 1)
  (func (export "load") (param i64) (result i64)
    (i64.load (local.get 0)))
  (func (export "store") (param i64 i64)
    (i64.store (local.get 0) (local.get 1))))
(assert_return (invoke "store" (i64.const 65528) (i64.const 42)))
(assert_return (invoke "load" (i64.const 65528)) (i64.const 42))
(assert_trap (invoke "load" (i64.const 65529))
  "out of bounds memory access")
(assert_trap (invoke "store" (i64.const 65536) (i64.const 1))
  "out of bounds memory access")
