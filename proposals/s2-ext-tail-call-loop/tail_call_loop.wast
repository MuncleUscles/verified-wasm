;; Iterated return_call: 100000 successive tail calls reuse one
;; frame, so the loop runs at constant call depth where an
;; ordinary recursive call chain would exhaust the stack.
(module
  (func $spin (export "spin") (param $n i32) (param $acc i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (local.get $acc))
      (else
        (return_call $spin
          (i32.sub (local.get $n) (i32.const 1))
          (i32.add (local.get $acc) (i32.const 3))))))
  (func $ping (export "ping") (param $n i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (i32.const 10))
      (else (return_call $pong (i32.sub (local.get $n) (i32.const 1))))))
  (func $pong (param $n i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (i32.const 20))
      (else (return_call $ping (i32.sub (local.get $n) (i32.const 1)))))))

(assert_return (invoke "spin" (i32.const 0) (i32.const 7)) (i32.const 7))
(assert_return (invoke "spin" (i32.const 1) (i32.const 7)) (i32.const 10))
(assert_return (invoke "spin" (i32.const 100000) (i32.const 0)) (i32.const 300000))
(assert_return (invoke "spin" (i32.const 99999) (i32.const 1)) (i32.const 299998))
(assert_return (invoke "ping" (i32.const 100000)) (i32.const 10))
(assert_return (invoke "ping" (i32.const 99999)) (i32.const 20))
(assert_return (invoke "ping" (i32.const 0)) (i32.const 10))
