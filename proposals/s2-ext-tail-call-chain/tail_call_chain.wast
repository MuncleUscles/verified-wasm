;; A three-function return_call cycle: $a tail-calls $b,
;; $b tail-calls $c and $c tail-calls $a, each step adding
;; its own amount to the accumulator. A chain of any length
;; reuses one frame, so 99999 steps complete without growing
;; the call stack; an ordinary-call chain of that length
;; would need 99999 frames. Strict Core 2.0 rejects
;; return_call; the tail-call proposal alone accepts this
;; module.
(module
  (func $a (export "chain") (param $n i32) (param $acc i32)
      (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (local.get $acc))
      (else
        (return_call $b
          (i32.sub (local.get $n) (i32.const 1))
          (i32.add (local.get $acc) (i32.const 1))))))
  (func $b (param $n i32) (param $acc i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (local.get $acc))
      (else
        (return_call $c
          (i32.sub (local.get $n) (i32.const 1))
          (i32.add (local.get $acc) (i32.const 2))))))
  (func $c (param $n i32) (param $acc i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (local.get $acc))
      (else
        (return_call $a
          (i32.sub (local.get $n) (i32.const 1))
          (i32.add (local.get $acc) (i32.const 3))))))
  (func $down (export "down") (param $n i64) (param $acc i64)
      (result i64)
    (if (result i64) (i64.eqz (local.get $n))
      (then (local.get $acc))
      (else
        (return_call $down
          (i64.sub (local.get $n) (i64.const 1))
          (i64.add (local.get $acc) (i64.const 1)))))))
;; zero steps: the accumulator is returned untouched
(assert_return (invoke "chain" (i32.const 0) (i32.const 10))
  (i32.const 10))
;; one step of the cycle adds 1, two steps add 1 + 2,
;; three steps complete the cycle adding 1 + 2 + 3
(assert_return (invoke "chain" (i32.const 1) (i32.const 10))
  (i32.const 11))
(assert_return (invoke "chain" (i32.const 2) (i32.const 10))
  (i32.const 13))
(assert_return (invoke "chain" (i32.const 3) (i32.const 10))
  (i32.const 16))
(assert_return (invoke "chain" (i32.const 4) (i32.const 10))
  (i32.const 17))
;; 99999 steps is 33333 full cycles, each adding 6
(assert_return (invoke "chain" (i32.const 99999) (i32.const 0))
  (i32.const 199998))
(assert_return (invoke "chain" (i32.const 100000) (i32.const 0))
  (i32.const 199999))
;; a plain self tail-call chain of 100000 steps
(assert_return (invoke "down" (i64.const 100000) (i64.const 0))
  (i64.const 100000))
(assert_return (invoke "down" (i64.const 0) (i64.const 42))
  (i64.const 42))
;; validation still bites under the proposal: a return_call
;; whose callee result type differs from the caller's, and
;; one naming an unknown function, are both rejected
(assert_invalid
  (module
    (func $g (result i64) (i64.const 1))
    (func (result i32) (return_call $g)))
  "type mismatch")
(assert_invalid
  (module
    (func (result i32) (return_call 7)))
  "unknown function")
