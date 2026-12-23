;; Custom page sizes bulk typing probe: byte-addressed
;; 1-byte pages with memory.copy/fill/init. Rejected by
;; strict Core-2.0 wasmtime; accepted with only
;; custom-page-sizes enabled.
(module
  (memory 32 (pagesize 1))
  (data $seg "abcd")
  (func (export "run") (result i32)
    (memory.init $seg (i32.const 0) (i32.const 0) (i32.const 4))
    (memory.fill (i32.const 8) (i32.const 0x5a) (i32.const 2))
    (memory.copy (i32.const 16) (i32.const 0) (i32.const 4))
    (i32.add (i32.load8_u (i32.const 19))
      (i32.load8_u (i32.const 9)))))
(assert_return (invoke "run") (i32.const 190))
(assert_invalid
  (module (memory 1 (pagesize 4096))
    (func (memory.fill (i32.const 0) (i32.const 0)
      (i32.const 0))))
  "invalid custom page size")
