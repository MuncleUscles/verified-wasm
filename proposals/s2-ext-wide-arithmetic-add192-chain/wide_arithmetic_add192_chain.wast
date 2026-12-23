;; Three-limb 192-bit add/sub chained from i64.add128/sub128:
;; the low 128-bit operation exposes no carry-out limb, so the
;; chain detects the outgoing carry/borrow by unsigned
;; comparison of the low result against the low operand and
;; feeds it into the high limb. Strict Core 2.0 rejects
;; i64.add128/sub128 outright; the wide-arithmetic proposal
;; alone accepts this module.
(module
  (func (export "add192")
      (param $a0 i64) (param $a1 i64) (param $a2 i64)
      (param $x0 i64) (param $x1 i64) (param $x2 i64)
      (result i64 i64 i64)
    (local $r0 i64) (local $t1 i64) (local $carry i64)
    (i64.add128 (local.get $a0) (local.get $a1)
                (local.get $x0) (local.get $x1))
    (local.set $t1)
    (local.set $r0)
    (local.set $carry
      (i64.extend_i32_u
        (i32.or
          (i64.lt_u (local.get $t1) (local.get $a1))
          (i32.and
            (i64.eq (local.get $t1) (local.get $a1))
            (i64.lt_u (local.get $r0) (local.get $a0))))))
    (local.get $r0)
    (local.get $t1)
    (i64.add
      (i64.add (local.get $a2) (local.get $x2))
      (local.get $carry)))
  (func (export "sub192")
      (param $a0 i64) (param $a1 i64) (param $a2 i64)
      (param $x0 i64) (param $x1 i64) (param $x2 i64)
      (result i64 i64 i64)
    (local $r0 i64) (local $t1 i64) (local $borrow i64)
    (i64.sub128 (local.get $a0) (local.get $a1)
                (local.get $x0) (local.get $x1))
    (local.set $t1)
    (local.set $r0)
    (local.set $borrow
      (i64.extend_i32_u
        (i32.or
          (i64.gt_u (local.get $t1) (local.get $a1))
          (i32.and
            (i64.eq (local.get $t1) (local.get $a1))
            (i64.gt_u (local.get $r0) (local.get $a0))))))
    (local.get $r0)
    (local.get $t1)
    (i64.sub
      (i64.sub (local.get $a2) (local.get $x2))
      (local.get $borrow))))
;; plain limb-wise sum, no carry anywhere
(assert_return
  (invoke "add192" (i64.const 5) (i64.const 7) (i64.const 9)
                    (i64.const 6) (i64.const 8) (i64.const 10))
  (i64.const 11) (i64.const 15) (i64.const 19))
;; low limb all-ones plus one carries into the middle limb
(assert_return
  (invoke "add192" (i64.const -1) (i64.const 0) (i64.const 0)
                    (i64.const 1) (i64.const 0) (i64.const 0))
  (i64.const 0) (i64.const 1) (i64.const 0))
;; carry propagates through the middle limb into the high limb
(assert_return
  (invoke "add192" (i64.const -1) (i64.const -1) (i64.const 0)
                    (i64.const 1) (i64.const 0) (i64.const 0))
  (i64.const 0) (i64.const 0) (i64.const 1))
;; all-ones plus one wraps the whole 192-bit chain to zero
(assert_return
  (invoke "add192" (i64.const -1) (i64.const -1) (i64.const -1)
                    (i64.const 1) (i64.const 0) (i64.const 0))
  (i64.const 0) (i64.const 0) (i64.const 0))
;; just below overflow: no carry leaves the low 128 bits
(assert_return
  (invoke "add192" (i64.const -2) (i64.const -1) (i64.const 3)
                    (i64.const 1) (i64.const 0) (i64.const 0))
  (i64.const -1) (i64.const -1) (i64.const 3))
;; plain limb-wise difference, no borrow anywhere
(assert_return
  (invoke "sub192" (i64.const 11) (i64.const 15) (i64.const 19)
                    (i64.const 6) (i64.const 8) (i64.const 10))
  (i64.const 5) (i64.const 7) (i64.const 9))
;; borrow out of the low limb is taken from the middle limb
(assert_return
  (invoke "sub192" (i64.const 0) (i64.const 1) (i64.const 0)
                    (i64.const 1) (i64.const 0) (i64.const 0))
  (i64.const -1) (i64.const 0) (i64.const 0))
;; borrow propagates through the middle limb from the high limb
(assert_return
  (invoke "sub192" (i64.const 0) (i64.const 0) (i64.const 1)
                    (i64.const 1) (i64.const 0) (i64.const 0))
  (i64.const -1) (i64.const -1) (i64.const 0))
;; zero minus one borrows through every limb: 2^192 - 1
(assert_return
  (invoke "sub192" (i64.const 0) (i64.const 0) (i64.const 0)
                    (i64.const 1) (i64.const 0) (i64.const 0))
  (i64.const -1) (i64.const -1) (i64.const -1))
;; validation still bites under the proposal: an i32 limb and
;; a missing fourth limb are both rejected
(assert_invalid
  (module (func (result i64 i64)
    (i64.add128 (i32.const 0) (i64.const 0)
                (i64.const 0) (i64.const 0))))
  "type mismatch")
(assert_invalid
  (module (func (result i64 i64)
    (i64.sub128 (i64.const 0) (i64.const 0) (i64.const 0))))
  "type mismatch")
