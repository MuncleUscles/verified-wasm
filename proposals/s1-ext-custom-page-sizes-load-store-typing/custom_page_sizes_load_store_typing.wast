;; Custom-page-sizes load/store round trips on a 1-byte-page
;; memory and on a Core 64KiB-page memory. Rejected by strict
;; Core 2.0 wasmtime; accepted with only custom-page-sizes.
(module
  (memory 16 (pagesize 1))
  (func (export "roundtrip") (result i32)
    (i32.store8 (i32.const 15) (i32.const 41))
    (i32.add (i32.load8_u (i32.const 15)) (i32.const 1)))
  (func (export "copy") (result i32)
    (i32.store (i32.const 8) (i32.load (i32.const 4)))
    (i32.load (i32.const 8))))
(assert_return (invoke "roundtrip") (i32.const 42))
(assert_return (invoke "copy") (i32.const 0))
(module
  (memory 1 (pagesize 65536))
  (func (export "run") (result i64)
    (i64.store (i32.const 0) (i64.const 42))
    (i64.load (i32.const 0))))
(assert_return (invoke "run") (i64.const 42))
(assert_invalid
  (module (memory 1 (pagesize 4096))
    (func (result i32) (i32.load (i32.const 0))))
  "invalid custom page size")
(assert_invalid
  (module (memory 16 (pagesize 1))
    (func (result i32) (i32.load8_u align=2 (i32.const 0))))
  "alignment must not be larger than natural")
