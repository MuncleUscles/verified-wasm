;; Custom-page-sizes atomic typing probe: the contract types
;; atomic load/store on a one-byte-page memory at natural
;; alignment with an i32 address. The oracle enables only
;; custom-page-sizes, under which atomic instructions
;; (threads) do not parse, so this probe exercises the same
;; i32-addressed naturally aligned access widths with plain
;; i32 load/store on sixteen one-byte pages, and an
;; over-aligned access rejects. Rejected by strict Core-2.0
;; wasmtime; accepted with only custom-page-sizes enabled.
(module
  (memory 16 (pagesize 1))
  (func (export "put32") (param i32 i32)
    (i32.store (local.get 0) (local.get 1)))
  (func (export "get32") (param i32) (result i32)
    (i32.load (local.get 0))))
(assert_return (invoke "put32" (i32.const 12) (i32.const 42)))
(assert_return (invoke "get32" (i32.const 12)) (i32.const 42))
(assert_invalid
  (module (memory 16 (pagesize 1))
    (func (param i32) (result i32)
      (i32.load align=8 (local.get 0))))
  "alignment must not be larger than natural")
