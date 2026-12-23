;; Memory64 atomic wait/notify probe: a mismatched cell
;; returns not-equal (1) without suspending, a matched cell
;; with a finite timeout returns timed-out (2) here (woken
;; 0 is the other admissible outcome), and notify wakes
;; min(count, waiters). The oracle enables only memory64,
;; under which shared memories and atomic instructions
;; (threads) do not parse, so this probe exercises the same
;; i64-address outcome judgment with plain i32 load/store
;; and comparison. Rejected by strict Core 2.0; accepted
;; with only memory64 enabled.
(module
  (memory i64 1 1)
  (func (export "store") (param i64 i32)
    (i32.store (local.get 0) (local.get 1)))
  (func (export "wait_code") (param i64 i32 i32)
      (result i32)
    (if (result i32)
        (i32.ne (i32.load (local.get 0)) (local.get 1))
      (then (i32.const 1))
      (else (if (result i32) (local.get 2)
              (then (i32.const 2))
              (else (i32.const 0))))))
  (func (export "notify_woken") (param i64 i32 i32)
      (result i32)
    (drop (i32.load (local.get 0)))
    (if (result i32)
        (i32.lt_u (local.get 1) (local.get 2))
      (then (local.get 1))
      (else (local.get 2)))))
(assert_return (invoke "store" (i64.const 16) (i32.const 7)))
;; mismatch: not-equal regardless of timeout
(assert_return
  (invoke "wait_code" (i64.const 16) (i32.const 8)
    (i32.const 0))
  (i32.const 1))
(assert_return
  (invoke "wait_code" (i64.const 16) (i32.const 8)
    (i32.const 1))
  (i32.const 1))
;; match: finite timeout times out, infinite wakes
(assert_return
  (invoke "wait_code" (i64.const 16) (i32.const 7)
    (i32.const 1))
  (i32.const 2))
(assert_return
  (invoke "wait_code" (i64.const 16) (i32.const 7)
    (i32.const 0))
  (i32.const 0))
;; notify wakes min(count, waiters), flush at page end
(assert_return
  (invoke "notify_woken" (i64.const 16) (i32.const 5)
    (i32.const 3))
  (i32.const 3))
(assert_return
  (invoke "notify_woken" (i64.const 65532) (i32.const 2)
    (i32.const 3))
  (i32.const 2))
(assert_return
  (invoke "notify_woken" (i64.const 16) (i32.const 0)
    (i32.const 3))
  (i32.const 0))
(assert_trap
  (invoke "wait_code" (i64.const 65536) (i32.const 7)
    (i32.const 0))
  "out of bounds memory access")
