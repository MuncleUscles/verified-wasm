;; Nested extended constant-expression trees in global
;; initializers: arithmetic over constants and an immutable
;; global.get, evaluated inside-out with wraparound at every
;; node. Strict Core 2.0 rejects these initializers; only the
;; extended-const proposal accepts them.
(module
  (global $g i32 (i32.const 40))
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

;; (1 + 40) * 2
(assert_return (invoke "a") (i32.const 82))
;; (-1 + 1) wraps to 0 at the inner node, then 0 * 12345
(assert_return (invoke "b") (i32.const 0))
;; (6 + 40) * 7 - (100 - 58) = 322 - 42
(assert_return (invoke "c") (i32.const 280))
;; 65536 * 65536 wraps to 0 at the inner node, then + 5
(assert_return (invoke "d") (i32.const 5))
;; (0 - 1) wraps to -1 at the inner node, then * 2
(assert_return (invoke "e") (i32.const -2))
;; (1000000 + 40) * 1000, no wraparound
(assert_return (invoke "f") (i32.const 1000040000))
