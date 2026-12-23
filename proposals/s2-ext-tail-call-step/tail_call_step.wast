;; return_call hands its operands to the callee and gives it the caller's
;; continuation. The caller's labels, locals and other operands are dropped.
(module
  (global $trace (mut i32) (i32.const 0))

  ;; 100000 activations. The non-tail version below exhausts the call stack.
  (func $even (export "even") (param $n i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (i32.const 1))
      (else (return_call $odd (i32.sub (local.get $n) (i32.const 1))))))
  (func $odd (export "odd") (param $n i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (i32.const 0))
      (else (return_call $even (i32.sub (local.get $n) (i32.const 1))))))
  (func $deep (export "deep_call") (param $n i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (i32.const 0))
      (else (i32.add (i32.const 1)
        (call $deep (i32.sub (local.get $n) (i32.const 1)))))))

  ;; Declared locals of the callee start at zero on every activation.
  (func $fresh (export "fresh_locals") (param $n i32) (param $sum i32) (result i32)
    (local $scratch i32)
    (local.set $scratch (i32.add (local.get $scratch) (i32.const 1)))
    (if (result i32) (i32.eqz (local.get $n))
      (then (local.get $sum))
      (else (return_call $fresh
        (i32.sub (local.get $n) (i32.const 1))
        (i32.add (local.get $sum) (local.get $scratch))))))

  ;; Callee with more parameters than the caller; operand order is preserved.
  (func $mix (param $a i32) (param $b i64) (param $c i32) (result i32)
    (i32.sub (i32.mul (local.get $a) (i32.wrap_i64 (local.get $b))) (local.get $c)))
  (func $widen (export "operands") (param $x i32) (result i32)
    (return_call $mix (local.get $x) (i64.const 10) (i32.const 3)))

  ;; Junk operands and three enclosing labels lie above the function frame.
  (func $from_labels (export "from_labels") (param $x i32) (result i32)
    (i32.const 111)
    (block (result i32)
      (i32.const 222)
      (loop (result i32)
        (i32.const 333)
        (block (result i32)
          (i32.const 444)
          (return_call $widen (local.get $x)))
        (i32.add))
      (i32.add))
    (i32.add))

  ;; An ordinary caller resumes with its own locals and saved operands.
  (func (export "resume_caller") (param $x i32) (result i32)
    (local $keep i32)
    (local.set $keep (i32.const 1000))
    (i32.add (local.get $keep) (call $from_labels (local.get $x))))

  ;; The store passes through; code after the tail call never runs.
  (func $mark (param $v i32)
    (global.set $trace (i32.add (i32.mul (global.get $trace) (i32.const 10)) (local.get $v))))
  (func (export "mark_then_tail") (param $v i32)
    (call $mark (i32.const 1))
    (return_call $mark (local.get $v))
    (call $mark (i32.const 9)))
  (func (export "trace") (result i32) (global.get $trace))

  (func $boom (result i32) (unreachable))
  (func (export "tail_trap") (result i32) (return_call $boom)))

(assert_return (invoke "even" (i32.const 0)) (i32.const 1))
(assert_return (invoke "even" (i32.const 100000)) (i32.const 1))
(assert_return (invoke "odd" (i32.const 100000)) (i32.const 0))
(assert_return (invoke "deep_call" (i32.const 40)) (i32.const 40))
(assert_exhaustion (invoke "deep_call" (i32.const 100000)) "call stack exhausted")
(assert_return (invoke "fresh_locals" (i32.const 50) (i32.const 0)) (i32.const 50))
(assert_return (invoke "operands" (i32.const 7)) (i32.const 67))
(assert_return (invoke "from_labels" (i32.const 7)) (i32.const 67))
(assert_return (invoke "resume_caller" (i32.const 7)) (i32.const 1067))
(assert_return (invoke "mark_then_tail" (i32.const 2)))
(assert_return (invoke "trace") (i32.const 12))
(assert_return (invoke "mark_then_tail" (i32.const 3)))
(assert_return (invoke "trace") (i32.const 1213))
(assert_trap (invoke "tail_trap") "unreachable")

;; The callee returns directly to the caller's caller, so results must agree.
(assert_invalid
  (module
    (func $wide (result i64) (i64.const 1))
    (func (result i32) (return_call $wide)))
  "type mismatch")
(assert_invalid
  (module (func (return_call 1)))
  "unknown function")
