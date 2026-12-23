;; Extended-const multiplication probe: a global initializer
;; multiplies two constants, and a
;; second wraps modulo 2^32. Rejected by strict Core-2.0
;; wasmtime; accepted with only extended-const enabled.
(module
  (global $base i32 (i32.const 21))
  (global $answer i32
    (i32.mul (i32.const 21) (i32.const 2)))
  (global $wrapped i32
    (i32.mul (i32.const 65536) (i32.const 65536)))
  (func (export "answer") (result i32) (global.get $answer))
  (func (export "wrapped") (result i32) (global.get $wrapped)))
(assert_return (invoke "answer") (i32.const 42))
(assert_return (invoke "wrapped") (i32.const 0))
