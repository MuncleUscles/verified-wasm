(module
  (global $g (export "g") i32 (i32.add (i32.const 40) (i32.const 2)))
  (global $h (export "h") i64 (i64.mul (i64.const 6) (i64.const 7)))
  (global $k (export "k") i32 (i32.sub (i32.const 44) (i32.const 2)))
  (memory (export "mem") 1)
  (data (i32.add (i32.const 16) (i32.const 16)) "abcd")
  (func (export "load") (result i32)
    (i32.load8_u (i32.const 32))))

(assert_return (invoke "load") (i32.const 97))
(assert_invalid
  (module (global i32 (i32.div_s (i32.const 40) (i32.const 2))))
  "constant expression required")
