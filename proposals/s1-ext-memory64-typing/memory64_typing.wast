;; Load, store, memory.size and memory.grow on a 64-bit
;; memory take and return i64 addresses and page counts:
;; rejected by strict Core 2.0, accepted with only the
;; memory64 proposal enabled.
(module
  (memory i64 1 4)
  (func (export "size") (result i64) memory.size)
  (func (export "grow") (param i64) (result i64)
    local.get 0 memory.grow)
  (func (export "put") (param i64 i64)
    local.get 0 local.get 1 i64.store)
  (func (export "get") (param i64) (result i64)
    local.get 0 i64.load)
  (func (export "put32") (param i64 i32)
    local.get 0 local.get 1 i32.store)
  (func (export "get8") (param i64) (result i32)
    local.get 0 i32.load8_u))
(assert_return (invoke "size") (i64.const 1))
(assert_return (invoke "put" (i64.const 16) (i64.const 0x0102030405060708)))
(assert_return (invoke "get" (i64.const 16)) (i64.const 0x0102030405060708))
(assert_return (invoke "put32" (i64.const 32) (i32.const 0x0badf00d)))
(assert_return (invoke "get8" (i64.const 32)) (i32.const 0x0d))
(assert_return (invoke "grow" (i64.const 2)) (i64.const 1))
(assert_return (invoke "size") (i64.const 3))
(assert_return (invoke "get" (i64.const 16)) (i64.const 0x0102030405060708))
