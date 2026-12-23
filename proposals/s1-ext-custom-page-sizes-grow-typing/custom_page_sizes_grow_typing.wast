;; Custom-page-sizes grow/size stack typing on a 1-byte-page
;; memory and on a Core 64KiB-page memory: memory.grow
;; consumes an i32 delta and produces an i32 result,
;; memory.size produces an i32 page count (in pages of the
;; declared size). Rejected by strict Core 2.0, accepted
;; with only custom-page-sizes.
(module
  (memory 16 64 (pagesize 1))
  (func (export "grow") (param i32) (result i32)
    (memory.grow (local.get 0)))
  (func (export "size") (result i32)
    (memory.size))
  (func (export "extra") (param i32) (result f64 i32)
    (f64.const 1.5)
    (memory.grow (local.get 0))))
(assert_return (invoke "size") (i32.const 16))
(assert_return (invoke "grow" (i32.const 16)) (i32.const 16))
(assert_return (invoke "size") (i32.const 32))
(assert_return (invoke "extra" (i32.const 32))
  (f64.const 1.5) (i32.const 32))
(assert_return (invoke "size") (i32.const 64))
;; one page past the declared maximum fails with -1
(assert_return (invoke "grow" (i32.const 1)) (i32.const -1))
(module
  (memory 1 2 (pagesize 65536))
  (func (export "grow") (param i32) (result i32)
    (memory.grow (local.get 0)))
  (func (export "size") (result i32)
    (memory.size)))
(assert_return (invoke "size") (i32.const 1))
(assert_return (invoke "grow" (i32.const 1)) (i32.const 1))
(assert_return (invoke "size") (i32.const 2))
;; a bad page size is refused outright
(assert_invalid
  (module (memory 1 (pagesize 4096))
    (func (result i32) (memory.size)))
  "invalid custom page size")
;; the memory64 i64 delta does not type this grow
(assert_invalid
  (module (memory 16 (pagesize 1))
    (func (param i64) (result i32)
      (memory.grow (local.get 0))))
  "type mismatch")
