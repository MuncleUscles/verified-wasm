;; Custom page sizes grow probe: 1-byte pages grow by bytes.
;; Rejected by strict Core-2.0 wasmtime; accepted with only
;; custom-page-sizes enabled.
(module
  (memory 10 100 (pagesize 1))
  (func (export "size") (result i32) (memory.size))
  (func (export "grow") (param i32) (result i32)
    (memory.grow (local.get 0))))
(assert_return (invoke "size") (i32.const 10))
(assert_return (invoke "grow" (i32.const 5)) (i32.const 10))
(assert_return (invoke "size") (i32.const 15))
(assert_return (invoke "grow" (i32.const 1000)) (i32.const -1))
(assert_return (invoke "size") (i32.const 15))
(assert_invalid
  (module (memory 1 2 (pagesize 4096)))
  "invalid custom page size")
