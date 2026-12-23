;; Custom page sizes validation: one-byte pages raise the page
;; bound to 2^32 pages of one byte each, so a 65537-page memory
;; (65537 bytes) validates and reports its size in bytes.
;; Rejected by strict Core 2.0, accepted with only the
;; custom-page-sizes proposal enabled.
(module
  (memory 65537 131072 (pagesize 1))
  (func (export "size") (result i32) memory.size)
  (func (export "grow") (param i32) (result i32)
    local.get 0 memory.grow)
  (func (export "put") (param i32 i32)
    local.get 0 local.get 1 i32.store8)
  (func (export "get") (param i32) (result i32)
    local.get 0 i32.load8_u))
(assert_return (invoke "size") (i32.const 65537))
(assert_return (invoke "put" (i32.const 65536) (i32.const 171)))
(assert_return (invoke "get" (i32.const 65536)) (i32.const 171))
(assert_trap (invoke "get" (i32.const 65537))
  "out of bounds memory access")
(assert_return (invoke "grow" (i32.const 1)) (i32.const 65537))
(assert_return (invoke "size") (i32.const 65538))
(assert_return (invoke "get" (i32.const 65537)) (i32.const 0))
;; The Core page size keeps the Core bound and size unit.
(module
  (memory 1 2 (pagesize 65536))
  (func (export "core_size") (result i32) memory.size))
(assert_return (invoke "core_size") (i32.const 1))
;; Inverted limits stay invalid at either page size.
(assert_invalid
  (module (memory 3 2 (pagesize 1)))
  "size minimum must not be greater than maximum")
(assert_invalid
  (module (memory 3 2 (pagesize 65536)))
  "size minimum must not be greater than maximum")
