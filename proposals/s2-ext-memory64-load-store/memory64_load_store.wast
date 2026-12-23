;; Loads and stores at i64 addresses on a 64-bit memory:
;; rejected by strict Core 2.0, accepted with only the
;; memory64 proposal enabled. An access ending flush with the
;; page end succeeds; one byte past it, or an offset that
;; overflows the i64 address, traps.
(module
  (memory i64 1 4)
  (func (export "put") (param i64 i64)
    local.get 0 local.get 1 i64.store)
  (func (export "get") (param i64) (result i64)
    local.get 0 i64.load)
  (func (export "get_off") (param i64) (result i32)
    local.get 0 i32.load offset=65532)
  (func (export "get8") (param i64) (result i32)
    local.get 0 i32.load8_u))
(assert_return (invoke "put" (i64.const 65528) (i64.const 0x123456789abcdef0)))
(assert_return (invoke "get" (i64.const 65528)) (i64.const 0x123456789abcdef0))
(assert_return (invoke "get_off" (i64.const 0)) (i32.const 0x12345678))
(assert_return (invoke "get8" (i64.const 65535)) (i32.const 0x12))
(assert_trap (invoke "get" (i64.const 65529))
  "out of bounds memory access")
(assert_trap (invoke "put" (i64.const 65529) (i64.const 0))
  "out of bounds memory access")
(assert_trap (invoke "get_off" (i64.const 1))
  "out of bounds memory access")
(assert_trap (invoke "get8" (i64.const 65536))
  "out of bounds memory access")
(assert_trap (invoke "get8" (i64.const -1))
  "out of bounds memory access")
