;; Frame reuse: 100000 nested return_calls must not grow the
;; call stack; each step only burns its own fuel unit.
(module
  (func $count (export "count") (param $n i32) (param $acc i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (local.get $acc))
      (else
        (return_call $count
          (i32.sub (local.get $n) (i32.const 1))
          (i32.add (local.get $acc) (i32.const 1))))))
  (func $even (export "even") (param $n i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (i32.const 1))
      (else (return_call $odd (i32.sub (local.get $n) (i32.const 1))))))
  (func $odd (param $n i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (i32.const 0))
      (else (return_call $even (i32.sub (local.get $n) (i32.const 1)))))))

(assert_return (invoke "count" (i32.const 0) (i32.const 7)) (i32.const 7))
(assert_return (invoke "count" (i32.const 100000) (i32.const 0)) (i32.const 100000))
(assert_return (invoke "count" (i32.const 100000) (i32.const 5)) (i32.const 100005))
(assert_return (invoke "even" (i32.const 100000)) (i32.const 1))
(assert_return (invoke "even" (i32.const 99999)) (i32.const 0))
