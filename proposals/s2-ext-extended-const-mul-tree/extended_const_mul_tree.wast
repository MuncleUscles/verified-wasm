;; Extended-const multiplication trees in global
;; initializers and a data-segment offset: left-associated
;; mul chains, a mixed mul/add tree and a sub/mul mix,
;; evaluated inside-out with wraparound at every node.
;; Strict Core 2.0 rejects these constant expressions; only
;; the extended-const proposal accepts them.
(module
  (memory (export "mem") 1)
  (global $a i32
    (i32.mul (i32.mul (i32.const 6) (i32.const 7))
             (i32.const 2)))
  (global $b i32
    (i32.mul (i32.mul (i32.const 3)
                      (i32.add (i32.const 10) (i32.const 5)))
             (i32.const 2)))
  (global $c i32
    (i32.mul (i32.mul (i32.const 65536) (i32.const 65536))
             (i32.const 5)))
  (global $d i32
    (i32.mul (i32.sub (i32.const 10) (i32.const 4))
             (i32.const 7)))
  (data (i32.mul (i32.add (i32.const 2) (i32.const 2))
                 (i32.const 4)) "hi")
  (func (export "a") (result i32) (global.get $a))
  (func (export "b") (result i32) (global.get $b))
  (func (export "c") (result i32) (global.get $c))
  (func (export "d") (result i32) (global.get $d))
  (func (export "load") (param i32) (result i32)
    (i32.load8_u (local.get 0))))
;; (6 * 7) * 2
(assert_return (invoke "a") (i32.const 84))
;; (3 * (10 + 5)) * 2
(assert_return (invoke "b") (i32.const 90))
;; (2^16 * 2^16) * 5 wraps at the inner node
(assert_return (invoke "c") (i32.const 0))
;; (10 - 4) * 7
(assert_return (invoke "d") (i32.const 42))
;; data offset (2 + 2) * 4 = 16 holds "hi"
(assert_return (invoke "load" (i32.const 16)) (i32.const 104))
(assert_return (invoke "load" (i32.const 17)) (i32.const 105))
(assert_return (invoke "load" (i32.const 15)) (i32.const 0))
