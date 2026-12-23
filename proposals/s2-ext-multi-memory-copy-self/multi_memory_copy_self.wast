;; memory.copy with the SAME memory index on both sides in a
;; two-memory module: destination and source ranges live in one
;; memory and may overlap, so the copy has snapshot (memmove)
;; semantics -- the bytes written are the pre-copy bytes even
;; when dst > src overlaps (a forward byte-by-byte copy would
;; smear). Distinct from the distinct-memory copy, where the
;; two indices differ and overlap is impossible. The copy is
;; all-or-nothing: either range out of bounds traps and changes
;; nothing; zero-length at the end succeeds, past the end
;; traps; the other memory is never disturbed.
(module
  (memory $m0 (export "m0") 1)
  (memory $m1 (export "m1") 1)
  (data (memory $m0) (i32.const 0) "abcdefgh")
  (data (memory $m1) (i32.const 0) "ABCDEFGH")
  (func (export "copy0") (param i32 i32 i32)
    (memory.copy $m0 $m0 (local.get 0) (local.get 1) (local.get 2)))
  (func (export "copy1") (param i32 i32 i32)
    (memory.copy $m1 $m1 (local.get 0) (local.get 1) (local.get 2)))
  (func (export "load0") (param i32) (result i32)
    (i32.load8_u $m0 (local.get 0)))
  (func (export "load1") (param i32) (result i32)
    (i32.load8_u $m1 (local.get 0)))
  (func (export "size0") (result i32) (memory.size $m0))
  (func (export "size1") (result i32) (memory.size $m1)))
(assert_return (invoke "size0") (i32.const 1))
(assert_return (invoke "size1") (i32.const 1))
;; forward overlap in m0: copy "abcde" from 0 to 2; snapshot
;; result is "ababcdeh" (smearing would give "abababah")
(invoke "copy0" (i32.const 2) (i32.const 0) (i32.const 5))
(assert_return (invoke "load0" (i32.const 0)) (i32.const 97))
(assert_return (invoke "load0" (i32.const 2)) (i32.const 97))
(assert_return (invoke "load0" (i32.const 3)) (i32.const 98))
(assert_return (invoke "load0" (i32.const 4)) (i32.const 99))
(assert_return (invoke "load0" (i32.const 5)) (i32.const 100))
(assert_return (invoke "load0" (i32.const 6)) (i32.const 101))
(assert_return (invoke "load0" (i32.const 7)) (i32.const 104))
;; m1 untouched by the copy inside m0
(assert_return (invoke "load1" (i32.const 2)) (i32.const 67))
;; backward overlap in m0: copy m0[3..7)="bcde" to 0, giving
;; "bcdecdeh"
(invoke "copy0" (i32.const 0) (i32.const 3) (i32.const 4))
(assert_return (invoke "load0" (i32.const 0)) (i32.const 98))
(assert_return (invoke "load0" (i32.const 1)) (i32.const 99))
(assert_return (invoke "load0" (i32.const 2)) (i32.const 100))
(assert_return (invoke "load0" (i32.const 3)) (i32.const 101))
(assert_return (invoke "load0" (i32.const 4)) (i32.const 99))
(assert_return (invoke "load0" (i32.const 7)) (i32.const 104))
;; forward overlap inside m1: copy "ABCDE" from 0 to 3, giving
;; "ABCABCDE"; m0 unchanged
(invoke "copy1" (i32.const 3) (i32.const 0) (i32.const 5))
(assert_return (invoke "load1" (i32.const 3)) (i32.const 65))
(assert_return (invoke "load1" (i32.const 5)) (i32.const 67))
(assert_return (invoke "load1" (i32.const 7)) (i32.const 69))
(assert_return (invoke "load0" (i32.const 0)) (i32.const 98))
;; zero-length copy at the very end succeeds, changes nothing
(invoke "copy0" (i32.const 65536) (i32.const 65536) (i32.const 0))
(assert_return (invoke "load0" (i32.const 0)) (i32.const 98))
;; zero-length copy past the end traps, on either side
(assert_trap (invoke "copy0" (i32.const 65537) (i32.const 65536) (i32.const 0))
  "out of bounds memory access")
(assert_trap (invoke "copy0" (i32.const 65536) (i32.const 65537) (i32.const 0))
  "out of bounds memory access")
;; destination overflow traps and writes nothing (byte at
;; 65534 stays 0, head byte unchanged)
(assert_trap (invoke "copy0" (i32.const 65534) (i32.const 0) (i32.const 5))
  "out of bounds memory access")
(assert_return (invoke "load0" (i32.const 65534)) (i32.const 0))
(assert_return (invoke "load0" (i32.const 0)) (i32.const 98))
;; source overflow traps likewise
(assert_trap (invoke "copy0" (i32.const 10) (i32.const 65535) (i32.const 2))
  "out of bounds memory access")
(assert_return (invoke "load0" (i32.const 10)) (i32.const 0))
;; validation: unknown memory index and i64 length rejected
(assert_invalid
  (module (memory 1) (memory 1)
    (func (memory.copy 2 2 (i32.const 0) (i32.const 0) (i32.const 0))))
  "unknown memory")
(assert_invalid
  (module (memory 1) (memory 1)
    (func (memory.copy 0 0 (i32.const 0) (i32.const 0) (i64.const 0))))
  "type mismatch")
