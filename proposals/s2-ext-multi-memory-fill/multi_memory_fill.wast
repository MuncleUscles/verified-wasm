;; memory.fill with an explicit memory index: the target memory
;; is named, which strict Core 2.0 rejects (it has at most one
;; memory and no indexed fill) and the multi-memory proposal
;; alone accepts. The fill is all-or-nothing: a range leaving
;; the target traps and changes nothing, a zero-length fill at
;; the very end succeeds, and the other memory is never
;; disturbed by a fill aimed at its neighbour.
(module
  (memory $dst (export "dst") 1)
  (memory $other (export "other") 1)
  (data (memory $other) (i32.const 10) "keep")
  (func (export "fill") (param i32 i32 i32)
    (memory.fill $dst
      (local.get 0) (local.get 1) (local.get 2)))
  (func (export "load_dst") (param i32) (result i32)
    (i32.load8_u $dst (local.get 0)))
  (func (export "load_other") (param i32) (result i32)
    (i32.load8_u $other (local.get 0)))
  (func (export "size_dst") (result i32)
    (memory.size $dst)))
(assert_return (invoke "size_dst") (i32.const 1))
;; fill dst[0..5) with 'A' (65); the byte after stays zero
(invoke "fill" (i32.const 0) (i32.const 65) (i32.const 5))
(assert_return (invoke "load_dst" (i32.const 0)) (i32.const 65))
(assert_return (invoke "load_dst" (i32.const 4)) (i32.const 65))
(assert_return (invoke "load_dst" (i32.const 5)) (i32.const 0))
;; the other memory is untouched by the fill
(assert_return (invoke "load_other" (i32.const 10)) (i32.const 107))
(assert_return (invoke "load_other" (i32.const 13)) (i32.const 112))
;; the fill value is taken modulo 256: 321 fills with 65
(invoke "fill" (i32.const 10) (i32.const 321) (i32.const 2))
(assert_return (invoke "load_dst" (i32.const 10)) (i32.const 65))
(assert_return (invoke "load_dst" (i32.const 11)) (i32.const 65))
;; a fill landing on the last byte of the target succeeds
(invoke "fill" (i32.const 65535) (i32.const 66) (i32.const 1))
(assert_return (invoke "load_dst" (i32.const 65535)) (i32.const 66))
;; a zero-length fill at the very end succeeds
(invoke "fill" (i32.const 65536) (i32.const 67) (i32.const 0))
;; overflow traps and writes no prefix of the range
(assert_trap (invoke "fill" (i32.const 65534) (i32.const 68) (i32.const 5))
  "out of bounds memory access")
(assert_return (invoke "load_dst" (i32.const 65534)) (i32.const 0))
(assert_return (invoke "load_dst" (i32.const 65535)) (i32.const 66))
;; validation still bites under the proposal: an unknown memory
;; index and an i64 length operand are both rejected
(assert_invalid
  (module (memory 1) (memory 1)
    (func (memory.fill 2 (i32.const 0) (i32.const 0) (i32.const 0))))
  "unknown memory")
(assert_invalid
  (module (memory 1) (memory 1)
    (func (memory.fill 0 (i32.const 0) (i32.const 0) (i64.const 0))))
  "type mismatch")
