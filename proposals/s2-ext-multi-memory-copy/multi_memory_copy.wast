;; memory.copy between two distinct memories: the destination and
;; source memory indices are explicit, which strict Core 2.0
;; rejects (it has at most one memory and no indexed copy) and
;; the multi-memory proposal alone accepts. The copy is
;; all-or-nothing: a range leaving either memory traps and
;; changes nothing, a zero-length copy at the very end of both
;; memories succeeds, and the source memory is never disturbed.
(module
  (memory $dst (export "dst") 1)
  (memory $src (export "src") 1)
  (data (memory $src) (i32.const 10) "hello world")
  (func (export "copy") (param i32 i32 i32)
    (memory.copy $dst $src
      (local.get 0) (local.get 1) (local.get 2)))
  (func (export "load_dst") (param i32) (result i32)
    (i32.load8_u $dst (local.get 0)))
  (func (export "load_src") (param i32) (result i32)
    (i32.load8_u $src (local.get 0)))
  (func (export "size_dst") (result i32)
    (memory.size $dst))
  (func (export "size_src") (result i32)
    (memory.size $src)))
;; both memories are one page
(assert_return (invoke "size_dst") (i32.const 1))
(assert_return (invoke "size_src") (i32.const 1))
;; copy "hello" from src[10..15) to dst[0..5)
(invoke "copy" (i32.const 0) (i32.const 10) (i32.const 5))
(assert_return (invoke "load_dst" (i32.const 0)) (i32.const 104))
(assert_return (invoke "load_dst" (i32.const 1)) (i32.const 101))
(assert_return (invoke "load_dst" (i32.const 2)) (i32.const 108))
(assert_return (invoke "load_dst" (i32.const 3)) (i32.const 108))
(assert_return (invoke "load_dst" (i32.const 4)) (i32.const 111))
(assert_return (invoke "load_dst" (i32.const 5)) (i32.const 0))
;; the source is unchanged by being copied from
(assert_return (invoke "load_src" (i32.const 10)) (i32.const 104))
(assert_return (invoke "load_src" (i32.const 14)) (i32.const 111))
;; copy " world" from src[15..21) to dst[5..11)
(invoke "copy" (i32.const 5) (i32.const 15) (i32.const 6))
(assert_return (invoke "load_dst" (i32.const 5)) (i32.const 32))
(assert_return (invoke "load_dst" (i32.const 6)) (i32.const 119))
(assert_return (invoke "load_dst" (i32.const 10)) (i32.const 100))
(assert_return (invoke "load_dst" (i32.const 11)) (i32.const 0))
;; a copy landing at the last byte of the destination succeeds
(invoke "copy" (i32.const 65535) (i32.const 10) (i32.const 1))
(assert_return (invoke "load_dst" (i32.const 65535)) (i32.const 104))
;; a zero-length copy at the very end of both memories succeeds
(invoke "copy" (i32.const 65536) (i32.const 65536) (i32.const 0))
;; destination overflow traps and writes nothing
(assert_trap (invoke "copy" (i32.const 65534) (i32.const 10) (i32.const 5))
  "out of bounds memory access")
(assert_return (invoke "load_dst" (i32.const 65534)) (i32.const 0))
;; source overflow traps likewise
(assert_trap (invoke "copy" (i32.const 100) (i32.const 65535) (i32.const 2))
  "out of bounds memory access")
(assert_return (invoke "load_dst" (i32.const 100)) (i32.const 0))
;; validation still bites under the proposal: an unknown memory
;; index and an i64 length operand are both rejected
(assert_invalid
  (module (memory 1) (memory 1)
    (func (memory.copy 0 2 (i32.const 0) (i32.const 0) (i32.const 0))))
  "unknown memory")
(assert_invalid
  (module (memory 1) (memory 1)
    (func (memory.copy 0 1 (i32.const 0) (i32.const 0) (i64.const 0))))
  "type mismatch")
