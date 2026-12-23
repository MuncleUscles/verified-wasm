;; i16x8.relaxed_dot_i8x16_i7x16_s in the proposal's fixed region:
;; every second-operand byte lane below is a 7-bit value (below
;; 64), so the signed and unsigned readings of that operand
;; coincide and all implementations the relaxed-simd proposal
;; allows agree on these results. The first operand's lanes are
;; signed bytes, including negative lanes (255 is -1, 128 is -128).
;; The deterministic signed refinement for second-operand lanes
;; outside the 7-bit range is committed in the contract and
;; deliberately not asserted here. Operands pass as low/high i64
;; halves (byte lane 0 is the low byte); the last scalar selects
;; the observed half of the result, 0 for low and 1 for high, so
;; each pair of assertions checks all eight i16 result lanes.
(module
  (func $pair (param $low i64) (param $high i64) (result v128)
    (i64x2.replace_lane 1 (i64x2.splat (local.get $low)) (local.get $high)))
  (func (export "dot") (param i64 i64 i64 i64 i32) (result i64)
    (local $chosen v128)
    (local.set $chosen
      (i16x8.relaxed_dot_i8x16_i7x16_s
        (call $pair (local.get 0) (local.get 1))
        (call $pair (local.get 2) (local.get 3))))
    (select (i64x2.extract_lane 1 (local.get $chosen))
            (i64x2.extract_lane 0 (local.get $chosen))
            (local.get 4))))
(assert_return (invoke "dot" (i64.const 578437695752307201) (i64.const 1157159078456920585) (i64.const 361417177238077441) (i64.const 940138559942690566) (i32.const 0)) (i64.const 19140418675671041))
(assert_return (invoke "dot" (i64.const 578437695752307201) (i64.const 1157159078456920585) (i64.const 361417177238077441) (i64.const 940138559942690566) (i32.const 1)) (i64.const 109213510747291772))
(assert_return (invoke "dot" (i64.const -4593670518267117825) (i64.const 5784376957523072010) (i64.const 289359587512025345) (i64.const 578720278864332037) (i32.const 0)) (i64.const 17179803645))
(assert_return (invoke "dot" (i64.const -4593670518267117825) (i64.const 5784376957523072010) (i64.const 289359587512025345) (i64.const 578720278864332037) (i32.const 1)) (i64.const 337773279205130390))
(assert_return (invoke "dot" (i64.const 4629840604669378688) (i64.const 289365106780807200) (i64.const 1157460427106369343) (i64.const 72341276695201800) (i32.const 0)) (i64.const 576495666084364544))
(assert_return (invoke "dot" (i64.const 4629840604669378688) (i64.const 289365106780807200) (i64.const 1157460427106369343) (i64.const 72341276695201800) (i32.const 1)) (i64.const 2251937261027840))
(assert_return (invoke "dot" (i64.const 1441151966825676810) (i64.const 2882303933819125790) (i64.const 218715965478078213) (i64.const 75731066715572994) (i32.const 0)) (i64.const 16888756303953970))
(assert_return (invoke "dot" (i64.const 1441151966825676810) (i64.const 2882303933819125790) (i64.const 218715965478078213) (i64.const 75731066715572994) (i32.const 1)) (i64.const 11259170871050300))
(assert_return (invoke "dot" (i64.const 0) (i64.const 0) (i64.const 4557430888798830399) (i64.const 4557430888798830399) (i32.const 0)) (i64.const 0))
(assert_return (invoke "dot" (i64.const 0) (i64.const 0) (i64.const 4557430888798830399) (i64.const 4557430888798830399) (i32.const 1)) (i64.const 0))
(assert_return (invoke "dot" (i64.const -1) (i64.const -1) (i64.const 72340172838076673) (i64.const 72340172838076673) (i32.const 0)) (i64.const -281479271743490))
(assert_return (invoke "dot" (i64.const -1) (i64.const -1) (i64.const 72340172838076673) (i64.const 72340172838076673) (i32.const 1)) (i64.const -281479271743490))
(assert_return (invoke "dot" (i64.const 9028502402423244900) (i64.const 8305100674042478170) (i64.const 1082337471571563530) (i64.const 3035450390568837913) (i32.const 0)) (i64.const 633584671859212168))
(assert_return (invoke "dot" (i64.const 9028502402423244900) (i64.const 8305100674042478170) (i64.const 1082337471571563530) (i64.const 3035450390568837913) (i32.const 1)) (i64.const 1945265742611808196))
