;; Multi-memory atomic typing probe: the contract types atomic
;; load/store at an explicit memory index. The oracle enables
;; only multi-memory, under which shared memories and atomic
;; instructions (threads) do not parse, so this probe exercises
;; the same indexed access on the second memory with plain
;; i64 load/store. Rejected by strict Core-2.0 wasmtime;
;; accepted with only multi-memory enabled.
(module
  (memory $a 1)
  (memory $b 1)
  (func (export "run") (result i64)
    (i64.store $b (i32.const 0) (i64.const 42))
    (i64.load $b (i32.const 0)))
  (func (export "load_a") (result i64)
    (i64.load $a (i32.const 0))))
(assert_return (invoke "run") (i64.const 42))
(assert_return (invoke "load_a") (i64.const 0))
