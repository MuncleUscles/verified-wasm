;; Custom page sizes typing probe: byte-addressed 1-byte pages.
;; Rejected by strict Core-2.0 wasmtime; accepted with only
;; custom-page-sizes enabled.
(module
  (memory 16 (pagesize 1))
  (func (export "run") (result i32)
    (i32.store8 (i32.const 15) (i32.const 41))
    (i32.add (i32.load8_u (i32.const 15)) (i32.const 1))))
(assert_return (invoke "run") (i32.const 42))
(assert_invalid
  (module (memory 1 (pagesize 4096))
    (func (result i32) (i32.load (i32.const 0))))
  "invalid custom page size")
