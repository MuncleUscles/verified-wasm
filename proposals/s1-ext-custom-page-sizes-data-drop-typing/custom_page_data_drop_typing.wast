;; data.drop typing on one-byte-page memory: declared
;; segment index types with no stack operands, unknown
;; index rejects. Rejected by strict Core-2.0 wasmtime;
;; accepted with only custom-page-sizes enabled.
(module
  (memory 16 (pagesize 1))
  (data $seg "abcd")
  (data $seg2 "xy")
  (func (export "drop2") (data.drop $seg2)))
(invoke "drop2")
(assert_invalid
  (module (memory 16 (pagesize 1)) (data "ab")
    (func (data.drop 1)))
  "unknown data segment")
