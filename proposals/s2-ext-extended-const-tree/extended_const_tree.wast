;; Nested extended constant-expression trees in global
;; initializers: arithmetic over constants, evaluated
;; inside-out with wraparound at every node. Strict Core 2.0
;; rejects these initializers; only extended-const accepts.
(module
  (global $a i32
    (i32.mul (i32.add (i32.const 1) (i32.const 40)) (i32.const 2)))
  (global $b i32
    (i32.mul (i32.add (i32.const -1) (i32.const 1)) (i32.const 12345)))
  (global $c i32
    (i32.sub
      (i32.mul (i32.add (i32.const 6) (i32.const 40)) (i32.const 7))
      (i32.sub (i32.const 100) (i32.const 58))))
  (global $d i32
    (i32.add (i32.mul (i32.const 65536) (i32.const 65536)) (i32.const 5)))
  (global $e i32
    (i32.mul (i32.sub (i32.const 0) (i32.const 1)) (i32.const 2)))
  (global $f i32
    (i32.mul (i32.add (i32.const 1000000) (i32.const 40)) (i32.const 1000)))
  (func (export "a") (result i32) (global.get $a))
  (func (export "b") (result i32) (global.get $b))
  (func (export "c") (result i32) (global.get $c))
  (func (export "d") (result i32) (global.get $d))
  (func (export "e") (result i32) (global.get $e))
  (func (export "f") (result i32) (global.get $f)))
(assert_return (invoke "a") (i32.const 82))
(assert_return (invoke "b") (i32.const 0))
(assert_return (invoke "c") (i32.const 280))
(assert_return (invoke "d") (i32.const 5))
(assert_return (invoke "e") (i32.const -2))
(assert_return (invoke "f") (i32.const 1000040000))
