;; Extended constant expressions in global initializers and
;; a data segment offset: rejected by strict Core 2.0,
;; accepted with only the extended-const proposal enabled.
;; Exported functions read the initialized globals back.
(module
  (global $answer i32
    (i32.add (i32.const 40) (i32.const 2)))
  (global $product i32
    (i32.mul (i32.const 6) (i32.const 7)))
  (global $diff i32
    (i32.sub (i32.const 50) (i32.const 8)))
  (global $wrapped i32
    (i32.add (i32.const -1) (i32.const 1)))
  (global $nested i32
    (i32.sub (i32.mul (i32.const 7) (i32.const 6))
             (i32.const 5)))
  (memory (export "mem") 1)
  (data (i32.add (i32.const 16) (i32.const 4)) "hi")
  (func (export "answer") (result i32) (global.get $answer))
  (func (export "product") (result i32) (global.get $product))
  (func (export "diff") (result i32) (global.get $diff))
  (func (export "wrapped") (result i32) (global.get $wrapped))
  (func (export "nested") (result i32) (global.get $nested))
  (func (export "load") (param i32) (result i32)
    (i32.load8_u (local.get 0))))
(assert_return (invoke "answer") (i32.const 42))
(assert_return (invoke "product") (i32.const 42))
(assert_return (invoke "diff") (i32.const 42))
(assert_return (invoke "wrapped") (i32.const 0))
(assert_return (invoke "nested") (i32.const 37))
(assert_return (invoke "load" (i32.const 19)) (i32.const 0))
(assert_return (invoke "load" (i32.const 20)) (i32.const 104))
(assert_return (invoke "load" (i32.const 21)) (i32.const 105))
(assert_return (invoke "load" (i32.const 22)) (i32.const 0))
;; validation still bites under the proposal: division is not
;; a constant-expression operator
(assert_invalid
  (module (global i32 (i32.div_s (i32.const 4) (i32.const 2))))
  "constant expression required")
