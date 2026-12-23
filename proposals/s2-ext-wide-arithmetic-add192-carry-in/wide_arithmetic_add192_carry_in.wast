;; Three-limb 192-bit addition with an incoming carry and an
;; outgoing carry, chained from i64.add128: the low 128-bit
;; operation exposes no carry-out limb, so the chain detects
;; the outgoing carry by unsigned comparison and feeds it,
;; together with the incoming carry, into the high limb, whose
;; own wraparound is the chain carry-out. Strict Core 2.0
;; rejects i64.add128 outright; the wide-arithmetic proposal
;; alone accepts this module.
(module
  (func (export "add192c")
      (param $a0 i64) (param $a1 i64) (param $a2 i64)
      (param $x0 i64) (param $x1 i64) (param $x2 i64)
      (param $carry i64)
      (result i64 i64 i64 i64)
    (local $r0 i64) (local $t1 i64) (local $c128 i64)
    (local $c1 i64) (local $c2 i64) (local $hi i64)
    (local $chi i64)
    (i64.add128 (local.get $a0) (local.get $a1)
                (local.get $x0) (local.get $x1))
    (local.set $t1)
    (local.set $r0)
    (local.set $c128
      (i64.extend_i32_u
        (i32.or
          (i64.lt_u (local.get $t1) (local.get $a1))
          (i32.and
            (i64.eq (local.get $t1) (local.get $a1))
            (i64.lt_u (local.get $r0) (local.get $a0))))))
    (local.set $r0 (i64.add (local.get $r0) (local.get $carry)))
    (local.set $c1
      (i64.extend_i32_u
        (i64.lt_u (local.get $r0) (local.get $carry))))
    (local.set $t1 (i64.add (local.get $t1) (local.get $c1)))
    (local.set $c2
      (i64.extend_i32_u
        (i64.lt_u (local.get $t1) (local.get $c1))))
    (local.set $hi (i64.add (local.get $a2) (local.get $x2)))
    (local.set $chi
      (i64.extend_i32_u
        (i64.lt_u (local.get $hi) (local.get $a2))))
    (local.set $hi
      (i64.add (local.get $hi)
        (i64.add (local.get $c128) (local.get $c2))))
    (local.get $r0)
    (local.get $t1)
    (local.get $hi)
    (i64.or (local.get $chi)
      (i64.extend_i32_u
        (i64.lt_u (local.get $hi)
          (i64.add (local.get $c128) (local.get $c2)))))))
;; plain limb-wise sum, no carry anywhere
(assert_return
  (invoke "add192c" (i64.const 9) (i64.const 7) (i64.const 5)
                    (i64.const 4) (i64.const 2) (i64.const 1)
                    (i64.const 0))
  (i64.const 13) (i64.const 9) (i64.const 6) (i64.const 0))
;; low limb carries into the middle limb
(assert_return
  (invoke "add192c" (i64.const -1) (i64.const 0) (i64.const 0)
                    (i64.const 1) (i64.const 0) (i64.const 0)
                    (i64.const 0))
  (i64.const 0) (i64.const 1) (i64.const 0) (i64.const 0))
;; middle limb carries into the high limb
(assert_return
  (invoke "add192c" (i64.const 0) (i64.const -1) (i64.const 0)
                    (i64.const 0) (i64.const 1) (i64.const 0)
                    (i64.const 0))
  (i64.const 0) (i64.const 0) (i64.const 1) (i64.const 0))
;; carry through every limb wraps and sets carry-out
(assert_return
  (invoke "add192c" (i64.const -1) (i64.const -1) (i64.const -1)
                    (i64.const 1) (i64.const 0) (i64.const 0)
                    (i64.const 0))
  (i64.const 0) (i64.const 0) (i64.const 0) (i64.const 1))
;; the incoming carry alone triggers the full wrap
(assert_return
  (invoke "add192c" (i64.const -1) (i64.const -1) (i64.const -1)
                    (i64.const 0) (i64.const 0) (i64.const 0)
                    (i64.const 1))
  (i64.const 0) (i64.const 0) (i64.const 0) (i64.const 1))
;; incoming carry with no wraparound just adds one
(assert_return
  (invoke "add192c" (i64.const 5) (i64.const 0) (i64.const 0)
                    (i64.const 7) (i64.const 0) (i64.const 0)
                    (i64.const 1))
  (i64.const 13) (i64.const 0) (i64.const 0) (i64.const 0))
