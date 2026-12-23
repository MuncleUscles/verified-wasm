;; Custom-page-sizes grow zero-fill probe: ten one-byte pages
;; grow by five and the new bytes 10..15 read as zero while
;; the old byte at 9 keeps its value. Rejected by strict
;; Core-2.0 wasmtime; accepted with only custom-page-sizes
;; enabled.
(module
  (memory 10 100 (pagesize 1))
  (func (export "size") (result i32) (memory.size))
  (func (export "grow") (param i32) (result i32)
    (memory.grow (local.get 0)))
  (func (export "put8") (param i32 i32)
    (i32.store8 (local.get 0) (local.get 1)))
  (func (export "get8") (param i32) (result i32)
    (i32.load8_u (local.get 0))))
(assert_return (invoke "put8" (i32.const 9) (i32.const 77)))
(assert_return (invoke "grow" (i32.const 5)) (i32.const 10))
(assert_return (invoke "size") (i32.const 15))
(assert_return (invoke "get8" (i32.const 9)) (i32.const 77))
(assert_return (invoke "get8" (i32.const 10)) (i32.const 0))
(assert_return (invoke "get8" (i32.const 14)) (i32.const 0))
(assert_return (invoke "grow" (i32.const 1000)) (i32.const -1))
(assert_return (invoke "size") (i32.const 15))
