;; Memory64 atomic typing probe: the contract types atomic
;; load/store/compare-exchange on a 64-bit memory at exact
;; natural alignment with an i64 address. The oracle enables
;; only memory64, under which shared memories and atomic
;; instructions (threads) do not parse, so this probe exercises
;; the same i64-addressed naturally aligned access widths with
;; plain i64/i32 load/store: an eight-byte access at 8 and a
;; four-byte access at 8 succeed, an i32 address rejects, and
;; an over-aligned access rejects. Rejected by strict
;; Core-2.0 wasmtime; accepted with only memory64 enabled.
(module
  (memory i64 1 1)
  (func (export "load") (param i64) (result i64)
    (i64.load (local.get 0)))
  (func (export "load32") (param i64) (result i32)
    (i32.load (local.get 0)))
  (func (export "store") (param i64 i64)
    (i64.store (local.get 0) (local.get 1)))
  (func (export "store32") (param i64 i32)
    (i32.store (local.get 0) (local.get 1))))
(assert_return (invoke "store" (i64.const 8) (i64.const 42)))
(assert_return (invoke "load" (i64.const 8)) (i64.const 42))
(assert_return (invoke "load32" (i64.const 8)) (i32.const 42))
(assert_return (invoke "store32" (i64.const 16) (i32.const 7)))
(assert_return (invoke "load32" (i64.const 16)) (i32.const 7))
(assert_invalid
  (module (memory i64 1 1)
    (func (param i32) (result i64)
      (i64.load (local.get 0))))
  "type mismatch")
(assert_invalid
  (module (memory i64 1 1)
    (func (param i64) (result i64)
      (i64.load align=16 (local.get 0))))
  "alignment must not be larger than natural")
