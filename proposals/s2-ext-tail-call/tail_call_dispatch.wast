(module
  (type $binary (func (param i32 i32) (result i32)))
  (func $fact (export "factorial") (type $binary)
    (param $n i32) (param $acc i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (local.get $acc))
      (else
        (return_call $fact
          (i32.sub (local.get $n) (i32.const 1))
          (i32.mul (local.get $acc) (local.get $n))))))
  (func $add (type $binary)
    (i32.add (local.get 0) (local.get 1)))
  (table 2 funcref)
  (elem (i32.const 0) $fact $add)
  (func (export "dispatch") (param $slot i32) (param $x i32) (param $y i32) (result i32)
    (return_call_indirect (type $binary)
      (local.get $x) (local.get $y) (local.get $slot))))

(assert_return (invoke "factorial" (i32.const 0) (i32.const 7)) (i32.const 7))
(assert_return (invoke "factorial" (i32.const 6) (i32.const 1)) (i32.const 720))
(assert_return (invoke "dispatch" (i32.const 0) (i32.const 5) (i32.const 2)) (i32.const 240))
(assert_return (invoke "dispatch" (i32.const 1) (i32.const 5) (i32.const 2)) (i32.const 7))
