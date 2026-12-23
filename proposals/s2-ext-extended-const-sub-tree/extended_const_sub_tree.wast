;; Extended-const subtraction trees in global initializers:
;; left-associated sub chains, a mixed sub/add tree and an
;; immutable global.get leaf, evaluated inside-out with
;; wraparound at every node. Strict Core 2.0 rejects these
;; initializers; only the extended-const proposal accepts.
(module
  (global $g i32 (i32.const 40))
  (global $a i32
    (i32.sub (i32.sub (i32.const 50) (i32.const 8))
             (i32.const 2)))
  (global $b i32
    (i32.sub (i32.sub (i32.const 100)
                      (i32.add (i32.const 10) (i32.const 5)))
             (i32.const 3)))
  (global $c i32
    (i32.sub (i32.const 40) (i32.const 2)))
  (global $d i32
    (i32.sub (i32.sub (i32.const 0) (i32.const 1))
             (i32.const 1)))
  (func (export "a") (result i32) (global.get $a))
  (func (export "b") (result i32) (global.get $b))
  (func (export "c") (result i32) (global.get $c))
  (func (export "d") (result i32) (global.get $d)))
;; (50 - 8) - 2
(assert_return (invoke "a") (i32.const 40))
;; (100 - (10 + 5)) - 3
(assert_return (invoke "b") (i32.const 82))
;; 40 - 2 through the global.get leaf
(assert_return (invoke "c") (i32.const 38))
;; (0 - 1) - 1 wraps at every node
(assert_return (invoke "d") (i32.const -2))
