;; Memory64 grow/size stack typing: memory.grow consumes
;; an i64 delta and produces an i64 result, memory.size
;; produces an i64 page count, preserving any extra caller
;; value below. Rejected by strict Core 2.0, accepted with
;; only the memory64 proposal.
(module
  (memory i64 1 4)
  (func (export "grow") (param i64) (result i64)
    (memory.grow (local.get 0)))
  (func (export "size") (result i64)
    (memory.size))
  (func (export "extra") (result f64 i64)
    (f64.const 1.5)
    (memory.size)))
(assert_return (invoke "size") (i64.const 1))
(assert_return (invoke "grow" (i64.const 2)) (i64.const 1))
(assert_return (invoke "size") (i64.const 3))
(assert_return (invoke "extra")
  (f64.const 1.5) (i64.const 3))
(assert_return (invoke "grow" (i64.const 1)) (i64.const 3))
(assert_return (invoke "size") (i64.const 4))
;; the memory32 i32 delta does not type a memory64 grow
(assert_invalid
  (module (memory i64 1 4)
    (func (param i32) (result i64)
      (memory.grow (local.get 0))))
  "type mismatch")
;; size produces i64, not i32
(assert_invalid
  (module (memory i64 1 4)
    (func (result i32) (memory.size)))
  "type mismatch")
;; grow without its operand has no typing
(assert_invalid
  (module (memory i64 1 4)
    (func (result i64) (memory.grow)))
  "type mismatch")
