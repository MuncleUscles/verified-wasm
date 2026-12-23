;; Custom-page-sizes atomic-bounds probe: the contract bounds a
;; naturally aligned atomic access inside pages * page_size.
;; The oracle enables only custom-page-sizes, under which atomic
;; instructions (threads) do not parse, so this probe exercises
;; the same one-byte-page capacity boundary with plain aligned
;; i32 load/store: sixteen pages are sixteen bytes, an aligned
;; four-byte access at 12 ends flush and succeeds, and accesses
;; at or past 16 trap. Rejected by strict Core-2.0 wasmtime;
;; accepted with only custom-page-sizes enabled.
(module
  (memory 16 (pagesize 1))
  (func (export "put32") (param i32 i32)
    (i32.store (local.get 0) (local.get 1)))
  (func (export "get32") (param i32) (result i32)
    (i32.load (local.get 0)))
  (func (export "get8") (param i32) (result i32)
    (i32.load8_u (local.get 0))))
(assert_return (invoke "put32" (i32.const 12) (i32.const 0x0badf00d)))
(assert_return (invoke "get32" (i32.const 12)) (i32.const 0x0badf00d))
(assert_return (invoke "get8" (i32.const 15)) (i32.const 0x0b))
(assert_trap (invoke "get32" (i32.const 16))
  "out of bounds memory access")
(assert_trap (invoke "get8" (i32.const 16))
  "out of bounds memory access")
