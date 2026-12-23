;; Load/store round trips at i64 addresses on a 64-bit
;; memory: rejected by strict Core 2.0, accepted with only
;; the memory64 proposal enabled. A store followed by a load
;; returns the stored value; a load feeding a store copies
;; the cell. An i32 address or an overaligned access is
;; invalid.
(module
  (memory i64 1)
  (func (export "roundtrip") (result i64)
    (i64.store (i64.const 8) (i64.const 42))
    (i64.load (i64.const 8)))
  (func (export "copy") (result i32)
    (i32.store (i64.const 16) (i32.load (i64.const 8)))
    (i32.load (i64.const 16)))
  (func (export "byte") (result i32)
    (i32.store8 (i64.const 65535) (i32.const 41))
    (i32.add (i32.load8_u (i64.const 65535)) (i32.const 1))))
(assert_return (invoke "roundtrip") (i64.const 42))
(assert_return (invoke "copy") (i32.const 42))
(assert_return (invoke "byte") (i32.const 42))
(assert_invalid
  (module (memory i64 1)
    (func (result i64) (i64.load (i32.const 0))))
  "type mismatch")
(assert_invalid
  (module (memory i64 1)
    (func (i64.store (i32.const 0) (i64.const 1))))
  "type mismatch")
(assert_invalid
  (module (memory i64 1)
    (func (result i32) (i32.load8_u align=2 (i64.const 0))))
  "alignment must not be larger than natural")
