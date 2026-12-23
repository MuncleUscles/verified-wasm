;; Extended i64 constant expressions in global
;; initializers: rejected by strict Core 2.0, accepted
;; with only the extended-const proposal enabled.
(module
  (global (export "answer") i64
    (i64.add (i64.const 40) (i64.const 2)))
  (global (export "product") i64
    (i64.mul (i64.const 4294967296) (i64.const 2)))
  (global (export "diff") i64
    (i64.sub (i64.const 50) (i64.const 8))))
(assert_return (get "answer") (i64.const 42))
(assert_return (get "product") (i64.const 8589934592))
(assert_return (get "diff") (i64.const 42))
