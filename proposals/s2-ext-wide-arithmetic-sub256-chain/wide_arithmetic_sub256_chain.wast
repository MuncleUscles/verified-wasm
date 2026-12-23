;; Four-limb 256-bit subtraction with an incoming borrow,
;; chained from two i64.sub128 operations: neither exposes a
;; borrow-out limb, so the chain detects the borrow out of
;; the low 128 bits by unsigned comparison, folds in the
;; incoming borrow, and feeds the total into the high 128
;; bits. Strict Core 2.0 rejects i64.sub128 outright; the
;; wide-arithmetic proposal alone accepts this module.
(module
  (func (export "sub256b")
      (param $a0 i64) (param $a1 i64) (param $a2 i64)
      (param $a3 i64)
      (param $x0 i64) (param $x1 i64) (param $x2 i64)
      (param $x3 i64) (param $borrow i64)
      (result i64 i64 i64 i64)
    (local $r0 i64) (local $r1 i64) (local $r2 i64)
    (local $r3 i64) (local $blo i64) (local $b1 i64)
    (local $b2 i64) (local $bmid i64)
    (i64.sub128 (local.get $a0) (local.get $a1)
                (local.get $x0) (local.get $x1))
    (local.set $r1)
    (local.set $r0)
    ;; borrow out of the low 128 bits: (a1,a0) < (x1,x0)
    (local.set $blo
      (i64.extend_i32_u
        (i32.or
          (i64.lt_u (local.get $a1) (local.get $x1))
          (i32.and
            (i64.eq (local.get $a1) (local.get $x1))
            (i64.lt_u (local.get $a0) (local.get $x0))))))
    ;; subtract the incoming borrow from the low 128 bits
    (local.set $b1
      (i64.extend_i32_u
        (i64.lt_u (local.get $r0) (local.get $borrow))))
    (local.set $r0 (i64.sub (local.get $r0) (local.get $borrow)))
    (local.set $b2
      (i64.extend_i32_u
        (i64.lt_u (local.get $r1) (local.get $b1))))
    (local.set $r1 (i64.sub (local.get $r1) (local.get $b1)))
    (local.set $bmid (i64.add (local.get $blo) (local.get $b2)))
    (i64.sub128 (local.get $a2) (local.get $a3)
                (local.get $x2) (local.get $x3))
    (local.set $r3)
    (local.set $r2)
    ;; subtract the chained borrow from the high 128 bits
    (local.set $b1
      (i64.extend_i32_u
        (i64.lt_u (local.get $r2) (local.get $bmid))))
    (local.set $r2 (i64.sub (local.get $r2) (local.get $bmid)))
    (local.set $r3 (i64.sub (local.get $r3) (local.get $b1)))
    (local.get $r0)
    (local.get $r1)
    (local.get $r2)
    (local.get $r3)))
;; plain limb-wise difference, no borrow anywhere
(assert_return
  (invoke "sub256b" (i64.const 9) (i64.const 7) (i64.const 5)
                    (i64.const 3)
                    (i64.const 4) (i64.const 2) (i64.const 1)
                    (i64.const 1) (i64.const 0))
  (i64.const 5) (i64.const 5) (i64.const 4) (i64.const 2))
;; low limb borrows into the second limb
(assert_return
  (invoke "sub256b" (i64.const 0) (i64.const 1) (i64.const 0)
                    (i64.const 0)
                    (i64.const 1) (i64.const 0) (i64.const 0)
                    (i64.const 0) (i64.const 0))
  (i64.const -1) (i64.const 0) (i64.const 0) (i64.const 0))
;; borrow crosses the 128-bit boundary into the third limb:
;; 2^128 - 1
(assert_return
  (invoke "sub256b" (i64.const 0) (i64.const 0) (i64.const 1)
                    (i64.const 0)
                    (i64.const 1) (i64.const 0) (i64.const 0)
                    (i64.const 0) (i64.const 0))
  (i64.const -1) (i64.const -1) (i64.const 0) (i64.const 0))
;; third limb borrows into the top limb: 2^192 - 2^128
(assert_return
  (invoke "sub256b" (i64.const 0) (i64.const 0) (i64.const 0)
                    (i64.const 1)
                    (i64.const 0) (i64.const 0) (i64.const 1)
                    (i64.const 0) (i64.const 0))
  (i64.const 0) (i64.const 0) (i64.const -1) (i64.const 0))
;; incoming borrow alone borrows through every limb
(assert_return
  (invoke "sub256b" (i64.const 0) (i64.const 0) (i64.const 0)
                    (i64.const 0)
                    (i64.const 0) (i64.const 0) (i64.const 0)
                    (i64.const 0) (i64.const 1))
  (i64.const -1) (i64.const -1) (i64.const -1) (i64.const -1))
;; zero minus one wraps the whole chain
(assert_return
  (invoke "sub256b" (i64.const 0) (i64.const 0) (i64.const 0)
                    (i64.const 0)
                    (i64.const 1) (i64.const 0) (i64.const 0)
                    (i64.const 0) (i64.const 0))
  (i64.const -1) (i64.const -1) (i64.const -1) (i64.const -1))
;; self minus incoming borrow wraps to 2^256 - 1
(assert_return
  (invoke "sub256b" (i64.const 5) (i64.const 6) (i64.const 7)
                    (i64.const 8)
                    (i64.const 5) (i64.const 6) (i64.const 7)
                    (i64.const 8) (i64.const 1))
  (i64.const -1) (i64.const -1) (i64.const -1) (i64.const -1))
