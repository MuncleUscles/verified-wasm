;; elem.drop typing beside one-byte-page memory: declared
;; segment index types with no stack operands, unknown
;; index rejects. Rejected by strict Core-2.0 wasmtime;
;; accepted with only custom-page-sizes enabled.
(module
  (memory 16 (pagesize 1))
  (table 10 funcref)
  (func $f)
  (elem $seg func $f $f)
  (elem $seg2 func $f)
  (func (export "drop2") (elem.drop $seg2)))
(invoke "drop2")
(assert_invalid
  (module (memory 16 (pagesize 1)) (table 10 funcref)
    (func $f) (elem func $f)
    (func (elem.drop 1)))
  "unknown elem segment")
