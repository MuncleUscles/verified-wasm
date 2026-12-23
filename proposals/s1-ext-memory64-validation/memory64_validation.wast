;; A 64-bit memory: rejected by strict Core 2.0, accepted with only
;; the memory64 proposal enabled. memory.size and memory.grow take
;; and return i64 page counts, and loads and stores take i64
;; addresses, including the active data segment offset.
(module
  (memory i64 1 3)
  (data (i64.const 16) "abcd")
  (func (export "size") (result i64) memory.size)
  (func (export "grow") (param i64) (result i64)
    local.get 0 memory.grow)
  (func (export "put") (param i64 i64)
    local.get 0 local.get 1 i64.store)
  (func (export "get") (param i64) (result i64)
    local.get 0 i64.load)
  (func (export "get8") (param i64) (result i32)
    local.get 0 i32.load8_u)
  (func (export "put32") (param i64 i32)
    local.get 0 local.get 1 i32.store)
  (func (export "get32") (param i64) (result i32)
    local.get 0 i32.load))
(assert_return (invoke "size") (i64.const 1))
;; The active data segment landed at its i64 offset.
(assert_return (invoke "get8" (i64.const 16)) (i32.const 97))
(assert_return (invoke "get8" (i64.const 19)) (i32.const 100))
(assert_return (invoke "get8" (i64.const 20)) (i32.const 0))
;; An eight-byte store flush with the end of the first page, read
;; back through an i64 address and through a 32-bit load.
(assert_return (invoke "put" (i64.const 65528) (i64.const 0x123456789abcdef0)))
(assert_return (invoke "get" (i64.const 65528)) (i64.const 0x123456789abcdef0))
(assert_return (invoke "get32" (i64.const 65532)) (i32.const 0x12345678))
(assert_trap (invoke "get" (i64.const 65529)) "out of bounds memory access")
(assert_trap (invoke "put" (i64.const 65529) (i64.const 0)) "out of bounds memory access")
(assert_trap (invoke "get" (i64.const -8)) "out of bounds memory access")
;; Growth is in i64 pages and respects the declared maximum of 3.
(assert_return (invoke "grow" (i64.const 1)) (i64.const 1))
(assert_return (invoke "size") (i64.const 2))
(assert_return (invoke "get" (i64.const 65528)) (i64.const 0x123456789abcdef0))
(assert_return (invoke "put32" (i64.const 131068) (i32.const 0x0badf00d)))
(assert_return (invoke "get32" (i64.const 131068)) (i32.const 0x0badf00d))
(assert_return (invoke "grow" (i64.const 2)) (i64.const -1))
(assert_return (invoke "size") (i64.const 2))
(assert_return (invoke "grow" (i64.const 1)) (i64.const 2))
(assert_return (invoke "size") (i64.const 3))
(assert_return (invoke "grow" (i64.const 1)) (i64.const -1))
(assert_return (invoke "grow" (i64.const 0)) (i64.const 3))
(assert_return (invoke "size") (i64.const 3))
;; An initially empty 64-bit memory validates, reports i64 size 0,
;; and grows from there.
(module
  (memory i64 0)
  (func (export "size0") (result i64) memory.size)
  (func (export "grow0") (param i64) (result i64)
    local.get 0 memory.grow))
(assert_return (invoke "size0") (i64.const 0))
(assert_return (invoke "grow0" (i64.const 0)) (i64.const 0))
(assert_return (invoke "grow0" (i64.const 1)) (i64.const 0))
(assert_return (invoke "size0") (i64.const 1))
;; But the remaining validation checks still bite: a declared
;; maximum below the minimum is invalid for a 64-bit memory too.
(assert_invalid
  (module (memory i64 2 1))
  "size minimum must not be greater than maximum")
