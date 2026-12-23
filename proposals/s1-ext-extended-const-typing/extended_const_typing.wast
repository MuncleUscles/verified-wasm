;; Extended constant expressions typed by their result: an
;; i64.add initializer for an i64 global, an i32.mul
;; initializer for an i32 global and an i32.sub data offset.
;; Rejected by strict Core 2.0, accepted with only the
;; extended-const proposal enabled.
(module
  (global $g (export "g") i64
    (i64.add (i64.const 40) (i64.const 2)))
  (global $h (export "h") i32
    (i32.mul (i32.const 6) (i32.const 7)))
  (global $k (export "k") i64
    (i64.sub (i64.const 50) (i64.const 8)))
  (memory (export "mem") 1)
  (data (i32.sub (i32.const 48) (i32.const 16)) "wxyz")
  (func (export "load") (result i32)
    (i32.load8_u (i32.const 32))))
(assert_return (invoke "load") (i32.const 119))
(assert_invalid
  (module (global i32 (i32.div_s (i32.const 40) (i32.const 2))))
  "constant expression required")
