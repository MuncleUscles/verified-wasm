;; memory.init on a memory64 memory: i64 destination, i32 segment
;; offset and byte count. Both bounds bite: the destination end
;; must fit the current memory and the source end must fit the
;; passive data segment, including for zero-length copies.
(module
  (memory i64 1 4)
  (data $seg "abcd")
  (func (export "size") (result i64) (memory.size))
  (func (export "grow") (param i64) (result i64) (memory.grow (local.get 0)))
  (func (export "init") (param i64 i32 i32)
    (memory.init $seg (local.get 0) (local.get 1) (local.get 2)))
  (func (export "read") (param i64) (result i32)
    (i32.load8_u (local.get 0))))

(assert_return (invoke "size") (i64.const 1))
(assert_return (invoke "init" (i64.const 0) (i32.const 0) (i32.const 4)))
(assert_return (invoke "read" (i64.const 0)) (i32.const 97))
(assert_return (invoke "read" (i64.const 3)) (i32.const 100))
(assert_return (invoke "init" (i64.const 65532) (i32.const 0) (i32.const 4)))
(assert_return (invoke "read" (i64.const 65535)) (i32.const 100))
;; Zero-length initialisation flush at both ends is accepted.
(assert_return (invoke "init" (i64.const 65536) (i32.const 4) (i32.const 0)))
;; One byte past either end traps, even with zero length.
(assert_trap (invoke "init" (i64.const 65537) (i32.const 0) (i32.const 0))
  "out of bounds memory access")
(assert_trap (invoke "init" (i64.const 0) (i32.const 5) (i32.const 0))
  "out of bounds memory access")
(assert_trap (invoke "init" (i64.const 65536) (i32.const 0) (i32.const 1))
  "out of bounds memory access")
(assert_trap (invoke "init" (i64.const 0) (i32.const 3) (i32.const 2))
  "out of bounds memory access")
;; After growth the first byte of the new page can be initialised,
;; but the segment bound is unchanged.
(assert_return (invoke "grow" (i64.const 1)) (i64.const 1))
(assert_return (invoke "size") (i64.const 2))
(assert_return (invoke "init" (i64.const 65536) (i32.const 0) (i32.const 4)))
(assert_return (invoke "read" (i64.const 65539)) (i32.const 100))
(assert_trap (invoke "init" (i64.const 0) (i32.const 4) (i32.const 1))
  "out of bounds memory access")
