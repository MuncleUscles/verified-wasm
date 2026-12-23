;; Extended-const global initializers and data offsets: i32/i64
;; add, sub and mul inside constant expressions, evaluated once
;; at instantiation with wraparound arithmetic. Strict Core 2.0
;; rejects every arithmetic initializer below (its constant
;; expressions are a single constant or a lone global.get of an
;; imported immutable global); the extended-const proposal alone
;; accepts them. Division and float arithmetic stay forbidden in
;; constant expressions, as the assert_invalid modules show.
(module
  (memory (export "mem") 1)
  (global $a i32 (i32.add (i32.const 40) (i32.const 2)))
  (global $b i64 (i64.mul (i64.const 6) (i64.const 7)))
  (global $c i32 (i32.sub (i32.const 10) (i32.const 25)))
  (global $d i64 (i64.add (i64.const -1) (i64.const 1)))
  (global $e i32 (i32.mul (i32.const 65536) (i32.const 65536)))
  (global $f i64 (i64.sub (i64.const 0) (i64.const 1)))
  (global $g i32
    (i32.add (i32.mul (i32.const 3) (i32.const 4)) (i32.const 5)))
  ;; the data offset is itself an extended constant expression:
  ;; "hi" lands at address 20, not at a plain constant offset
  (data (i32.add (i32.const 16) (i32.const 4)) "hi")
  (func (export "a") (result i32) (global.get $a))
  (func (export "b") (result i64) (global.get $b))
  (func (export "c") (result i32) (global.get $c))
  (func (export "d") (result i64) (global.get $d))
  (func (export "e") (result i32) (global.get $e))
  (func (export "f") (result i64) (global.get $f))
  (func (export "g") (result i32) (global.get $g))
  (func (export "load") (param i32) (result i32)
    (i32.load8_u (local.get 0))))
(assert_return (invoke "a") (i32.const 42))
(assert_return (invoke "b") (i64.const 42))
(assert_return (invoke "c") (i32.const -15))
(assert_return (invoke "d") (i64.const 0))
;; 2^16 * 2^16 wraps to zero in an i32 initializer; no trap
(assert_return (invoke "e") (i32.const 0))
(assert_return (invoke "f") (i64.const -1))
;; nested extended constants evaluate inside-out
(assert_return (invoke "g") (i32.const 17))
;; the extended-const data offset placed "hi" at 20..22
(assert_return (invoke "load" (i32.const 19)) (i32.const 0))
(assert_return (invoke "load" (i32.const 20)) (i32.const 104))
(assert_return (invoke "load" (i32.const 21)) (i32.const 105))
(assert_return (invoke "load" (i32.const 22)) (i32.const 0))
;; validation still bites under the proposal: division is not a
;; constant-expression operator, an i64 expression does not
;; initialize an i32 global, and float arithmetic is not extended
(assert_invalid
  (module (global i32 (i32.div_s (i32.const 4) (i32.const 2))))
  "constant expression required")
(assert_invalid
  (module (global i32 (i64.add (i64.const 1) (i64.const 2))))
  "type mismatch")
(assert_invalid
  (module (global f32 (f32.add (f32.const 1) (f32.const 2))))
  "constant expression required")
