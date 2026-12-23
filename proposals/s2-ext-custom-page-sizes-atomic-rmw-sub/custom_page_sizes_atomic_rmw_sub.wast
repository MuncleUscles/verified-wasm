;; Atomic rmw.sub on a 1-byte-page memory (16 pages = 16
;; bytes) and on a Core 64KiB-page memory: it returns the
;; old cell and leaves old - delta (wrapping modulo
;; 2^32). The oracle enables only custom-page-sizes, under
;; which shared memories and atomic instructions (threads)
;; do not parse, so this probe exercises the same
;; page-size-scaled read-modify-write transition with plain
;; i32 load/store and arithmetic. Rejected by strict
;; Core 2.0; accepted with only custom-page-sizes enabled.
(module
  (memory 16 16 (pagesize 1))
  (func (export "seed")
    (i32.store (i32.const 0) (i32.const 7)))
  (func (export "rmw") (param i32 i32) (result i32)
    (local $old i32)
    (local.set $old (i32.load (local.get 0)))
    (i32.store (local.get 0)
      (i32.sub (local.get $old) (local.get 1)))
    (local.get $old))
  (func (export "get") (param i32) (result i32)
    (i32.load (local.get 0))))
(assert_return (invoke "seed"))
(assert_return (invoke "rmw" (i32.const 0) (i32.const 41))
  (i32.const 7))
(assert_return (invoke "get" (i32.const 0)) (i32.const -34))
(assert_return (invoke "rmw" (i32.const 0) (i32.const -48))
  (i32.const -34))
(assert_return (invoke "get" (i32.const 0)) (i32.const 14))
;; flush with the 16-byte end
(assert_return (invoke "rmw" (i32.const 12) (i32.const 42))
  (i32.const 0))
(assert_return (invoke "get" (i32.const 12)) (i32.const -42))
(assert_trap (invoke "rmw" (i32.const 16) (i32.const 1))
  "out of bounds memory access")
(module
  (memory 1 1 (pagesize 65536))
  (func (export "rmw") (param i32 i32) (result i32)
    (local $old i32)
    (local.set $old (i32.load (local.get 0)))
    (i32.store (local.get 0)
      (i32.sub (local.get $old) (local.get 1)))
    (local.get $old))
  (func (export "get") (param i32) (result i32)
    (i32.load (local.get 0))))
(assert_return (invoke "rmw" (i32.const 65532) (i32.const 42))
  (i32.const 0))
(assert_return (invoke "get" (i32.const 65532)) (i32.const -42))
(assert_invalid
  (module (memory 1 1 (pagesize 4096))
    (func (result i32)
      (i32.load (i32.const 0))))
  "invalid custom page size")
