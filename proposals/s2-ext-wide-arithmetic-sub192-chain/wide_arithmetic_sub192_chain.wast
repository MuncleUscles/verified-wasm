;; Three-limb 192-bit subtraction with an incoming borrow,
;; chained from i64.sub128: the low 128-bit operation exposes
;; no borrow-out limb, so the chain detects the outgoing
;; borrow by unsigned comparison and feeds it, together with
;; the incoming borrow, into the high limb. Strict Core 2.0
;; rejects i64.sub128 outright; the wide-arithmetic proposal
;; alone accepts this module.
(module
  (func (export "sub192b")
      (param $a0 i64) (param $a1 i64) (param $a2 i64)
      (param $x0 i64) (param $x1 i64) (param $x2 i64)
      (param $borrow i64)
      (result i64 i64 i64)
    (local $r0 i64) (local $t1 i64) (local $b128 i64)
    (local $b1 i64) (local $b2 i64)
    (i64.sub128 (local.get $a0) (local.get $a1)
                (local.get $x0) (local.get $x1))
    (local.set $t1)
    (local.set $r0)
    (local.set $b128
      (i64.extend_i32_u
        (i32.or
          (i64.gt_u (local.get $t1) (local.get $a1))
          (i32.and
            (i64.eq (local.get $t1) (local.get $a1))
            (i64.gt_u (local.get $r0) (local.get $a0))))))
    (local.set $b1
      (i64.extend_i32_u
        (i64.lt_u (local.get $r0) (local.get $borrow))))
    (local.set $r0 (i64.sub (local.get $r0) (local.get $borrow)))
    (local.set $b2
      (i64.extend_i32_u
        (i64.lt_u (local.get $t1) (local.get $b1))))
    (local.set $t1 (i64.sub (local.get $t1) (local.get $b1)))
    (local.get $r0)
    (local.get $t1)
    (i64.sub
      (i64.sub (local.get $a2) (local.get $x2))
      (i64.add (local.get $b128) (local.get $b2)))))
;; plain limb-wise difference, no borrow anywhere
(assert_return
  (invoke "sub192b" (i64.const 9) (i64.const 7) (i64.const 5)
                    (i64.const 4) (i64.const 2) (i64.const 1)
                    (i64.const 0))
  (i64.const 5) (i64.const 5) (i64.const 4))
;; low limb borrows into the middle limb
(assert_return
  (invoke "sub192b" (i64.const 0) (i64.const 1) (i64.const 0)
                    (i64.const 1) (i64.const 0) (i64.const 0)
                    (i64.const 0))
  (i64.const -1) (i64.const 0) (i64.const 0))
;; incoming borrow alone borrows through every limb
(assert_return
  (invoke "sub192b" (i64.const 0) (i64.const 0) (i64.const 0)
                    (i64.const 0) (i64.const 0) (i64.const 0)
                    (i64.const 1))
  (i64.const -1) (i64.const -1) (i64.const -1))
;; zero minus one wraps the whole chain
(assert_return
  (invoke "sub192b" (i64.const 0) (i64.const 0) (i64.const 0)
                    (i64.const 1) (i64.const 0) (i64.const 0)
                    (i64.const 0))
  (i64.const -1) (i64.const -1) (i64.const -1))
