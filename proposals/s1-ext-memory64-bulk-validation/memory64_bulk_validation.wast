;; Bulk memory on a 64-bit memory: memory.copy, memory.fill and
;; memory.init take i64 memory addresses; fill/copy take i64 byte counts, init an i32 count.
;; Rejected by strict Core 2.0, accepted with memory64 enabled.
(module
  (memory i64 1)
  (data $seg "wxyz")
  (func (export "fill") (param i64 i32 i64)
    (memory.fill (local.get 0) (local.get 1) (local.get 2)))
  (func (export "copy") (param i64 i64 i64)
    (memory.copy (local.get 0) (local.get 1) (local.get 2)))
  (func (export "init") (param i64 i32 i32)
    (memory.init $seg (local.get 0) (local.get 1) (local.get 2)))
  (func (export "get8") (param i64) (result i32)
    (i32.load8_u (local.get 0))))
(assert_return (invoke "fill" (i64.const 100) (i32.const 0xab) (i64.const 4)))
(assert_return (invoke "get8" (i64.const 103)) (i32.const 0xab))
(assert_return (invoke "copy" (i64.const 200) (i64.const 100) (i64.const 4)))
(assert_return (invoke "get8" (i64.const 200)) (i32.const 0xab))
(assert_return (invoke "init" (i64.const 300) (i32.const 0) (i32.const 4)))
(assert_return (invoke "get8" (i64.const 300)) (i32.const 119))
(assert_return (invoke "get8" (i64.const 303)) (i32.const 122))
;; Ranges ending flush at the page end are accepted; one byte
;; past traps, for each bulk form.
(assert_return (invoke "fill" (i64.const 65532) (i32.const 1) (i64.const 4)))
(assert_trap (invoke "fill" (i64.const 65533) (i32.const 1) (i64.const 4))
  "out of bounds memory access")
(assert_trap (invoke "copy" (i64.const 65533) (i64.const 0) (i64.const 4))
  "out of bounds memory access")
(assert_trap (invoke "init" (i64.const 65533) (i32.const 0) (i32.const 4))
  "out of bounds memory access")
(assert_trap (invoke "init" (i64.const 0) (i32.const 1) (i32.const 4))
  "out of bounds memory access")
