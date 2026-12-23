/*
 * VerifiedWasm (`verifiedwasm.org`) — Full W3C WebAssembly Core 2.0 C-ABI (`libverified_wasm.so`)
 * Built in Anthropic's Rattle + AnTT (`x86-model`) with Zero Axioms and Zero Fallback Engines.
 *
 * Zero-Docker C11 / C++ Quickstart on x86-64 Linux:
 *   cc -std=c11 -O3 app.c -Iinclude -Llib -lverified_wasm -Wl,-rpath,'$ORIGIN/lib' -o app
 */
#ifndef VERIFIED_WASM_H
#define VERIFIED_WASM_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* W3C Trap Codes returned in `verified_wasm_receipt_t.trap_code`. */
#define VERIFIED_WASM_TRAP_NONE                 0u
#define VERIFIED_WASM_TRAP_UNREACHABLE          1u
#define VERIFIED_WASM_TRAP_OUT_OF_FUEL          2u
#define VERIFIED_WASM_TRAP_OOB_MEMORY           3u
#define VERIFIED_WASM_TRAP_DIV_BY_ZERO          4u
#define VERIFIED_WASM_TRAP_INT_OVERFLOW         5u
#define VERIFIED_WASM_TRAP_CALL_STACK_EXHAUSTED 6u
#define VERIFIED_WASM_TRAP_INDIRECT_CALL_FAULT  7u
#define VERIFIED_WASM_TRAP_UNVERIFIED_STUB      9u

/* W3C Core 2.0 Value Type Tags (`verified_wasm_receipt_t.result_type` & `verified_wasm_val_t.val_type`). */
#define VERIFIED_WASM_VALTYPE_I32       0u
#define VERIFIED_WASM_VALTYPE_I64       1u
#define VERIFIED_WASM_VALTYPE_F32       2u
#define VERIFIED_WASM_VALTYPE_F64       3u
#define VERIFIED_WASM_VALTYPE_V128      4u
#define VERIFIED_WASM_VALTYPE_FUNCREF   5u
#define VERIFIED_WASM_VALTYPE_EXTERNREF 6u

/* Stage-1 Validation & Instantiation Error Codes (`rc < 0`). */
#define VERIFIED_WASM_OK                           0
#define VERIFIED_WASM_ERR_UNEXPECTED_EOF          (-1)
#define VERIFIED_WASM_ERR_BAD_MAGIC_OR_VERSION    (-2)
#define VERIFIED_WASM_ERR_OVERLONG_LEB128         (-3)
#define VERIFIED_WASM_ERR_SECTION_ORDER           (-4)
#define VERIFIED_WASM_ERR_INVALID_TYPE_OR_OP      (-5)
#define VERIFIED_WASM_ERR_MEMORY_LIMIT            (-6)
#define VERIFIED_WASM_ERR_FLOATS_DISABLED         (-7)
#define VERIFIED_WASM_ERR_ALIGNMENT               (-8)
#define VERIFIED_WASM_ERR_TYPE_MISMATCH           (-9)
#define VERIFIED_WASM_ERR_STACK_UNDERFLOW         (-10)
#define VERIFIED_WASM_ERR_CONTROL_MISMATCH        (-11)
#define VERIFIED_WASM_ERR_UNKNOWN_INDEX           (-12)
#define VERIFIED_WASM_ERR_DUPLICATE_EXPORT        (-13)
#define VERIFIED_WASM_ERR_INVALID_UTF8            (-14)
#define VERIFIED_WASM_ERR_CODE_COUNT_MISMATCH     (-15)
#define VERIFIED_WASM_ERR_TOO_MANY_LOCALS         (-16)
#define VERIFIED_WASM_ERR_UNKNOWN_IMPORT          (-200)
#define VERIFIED_WASM_ERR_INCOMPATIBLE_IMPORT_TYPE (-201)
#define VERIFIED_WASM_ERR_STUB_SOCKET_BASE        (-1000)

typedef uint64_t verified_wasm_handle_t;
typedef uint64_t verified_wasm_store_t;

typedef struct {
    uint32_t wasm_floats_enabled; /* 1 = allow f32/f64, 0 = reject any float type/opcode */
    uint32_t max_memory_pages;    /* W3C 64KiB page cap (<= 65536) */
} verified_wasm_config_t;

typedef struct {
    uint32_t trap_code;      /* VERIFIED_WASM_TRAP_* (0 = normal completion) */
    uint32_t has_value;      /* 1 if function returned a value, 0 otherwise */
    uint64_t value_bits;     /* Raw 32-bit (zero-extended) or 64-bit return value bits */
    uint32_t result_type;    /* VERIFIED_WASM_VALTYPE_* */
    uint32_t _pad;
    uint64_t fuel_remaining; /* Exact remaining deterministic fuel */
    uint64_t fuel_consumed;  /* Exact consumed deterministic fuel */
} verified_wasm_receipt_t;

typedef struct {
    uint32_t val_type; /* VERIFIED_WASM_VALTYPE_* (0..6) */
    uint32_t is_null;  /* 1 if null funcref/externref, 0 otherwise */
    uint64_t lo;       /* Scalar bits, v128 low 64 bits, or non-null ref address/id */
    uint64_t hi;       /* v128 high 64 bits (0 for scalar/ref) */
} verified_wasm_val_t;

typedef struct {
    uint32_t trap_code;      /* VERIFIED_WASM_TRAP_* (0 = normal completion) */
    uint32_t num_values;     /* Total number of return values produced */
    uint64_t fuel_remaining; /* Exact remaining deterministic fuel */
    uint64_t fuel_consumed;  /* Exact consumed deterministic fuel */
} verified_wasm_multi_receipt_t;

/* Stage 1: Validate a Full W3C WebAssembly Core 2.0 `.wasm` binary buffer. Returns 0 on valid module, < 0 on rejection. */
int32_t verified_wasm_validate(
    const uint8_t *wasm_ptr,
    size_t wasm_len,
    const verified_wasm_config_t *cfg_ptr
);

/* Stage 2 + 3: Instantiate standalone module (allocates guarded SFI linear memory, runs data/elem/start, compiles & W^X-maps x86-64 JIT). */
verified_wasm_handle_t verified_wasm_instantiate(
    const uint8_t *wasm_ptr,
    size_t wasm_len,
    const verified_wasm_config_t *cfg_ptr,
    int32_t *out_err
);

/* Stage 2: Execute exported function on the Deterministic Fuel-Metered Interpreter. */
int32_t verified_wasm_call_metered(
    verified_wasm_handle_t handle,
    const uint8_t *export_name_ptr,
    size_t export_name_len,
    const uint64_t *args_ptr,
    size_t args_len,
    uint64_t initial_fuel,
    verified_wasm_receipt_t *out_receipt
);

/* Stage 3: Execute exported function natively on the Single-Pass x86-64 Baseline JIT (strict W^X `r-xp`). */
int32_t verified_wasm_call_jit_metered(
    verified_wasm_handle_t handle,
    const uint8_t *export_name_ptr,
    size_t export_name_len,
    const uint64_t *args_ptr,
    size_t args_len,
    uint64_t initial_fuel,
    verified_wasm_receipt_t *out_receipt
);

/* Full Core 2.0 Multi-Value / v128 / Reference Call on a standalone instance (`use_jit`: 0 = Stage-2 Interp, 1 = Stage-3 W^X JIT). */
int32_t verified_wasm_call_multi_metered(
    verified_wasm_handle_t handle,
    uint32_t use_jit,
    const uint8_t *export_name_ptr,
    size_t export_name_len,
    const verified_wasm_val_t *args_ptr,
    size_t args_len,
    uint64_t initial_fuel,
    verified_wasm_val_t *out_values_ptr,
    size_t out_values_cap,
    verified_wasm_multi_receipt_t *out_receipt
);

/* Read an exported global value from a standalone instance. */
int32_t verified_wasm_get_global(
    verified_wasm_handle_t handle,
    const uint8_t *export_name_ptr,
    size_t export_name_len,
    verified_wasm_val_t *out_val
);

/* Multi-Module W3C Core 2.0 Store & Two-Phase Linker (`include_spectest`: 1 = pre-register W3C `spectest` host module). */
verified_wasm_store_t verified_wasm_store_new(uint32_t include_spectest);
int32_t verified_wasm_store_destroy(verified_wasm_store_t store);

int32_t verified_wasm_store_instantiate(
    verified_wasm_store_t store,
    const uint8_t *wasm_ptr,
    size_t wasm_len,
    const verified_wasm_config_t *cfg_ptr,
    int32_t *out_err
);

int32_t verified_wasm_store_register(
    verified_wasm_store_t store,
    const uint8_t *mod_name_ptr,
    size_t mod_name_len,
    uint32_t inst_id
);

int32_t verified_wasm_store_call_multi_metered(
    verified_wasm_store_t store,
    uint32_t inst_id,
    uint32_t use_jit,
    const uint8_t *export_name_ptr,
    size_t export_name_len,
    const verified_wasm_val_t *args_ptr,
    size_t args_len,
    uint64_t initial_fuel,
    verified_wasm_val_t *out_values_ptr,
    size_t out_values_cap,
    verified_wasm_multi_receipt_t *out_receipt
);

int32_t verified_wasm_store_get_global(
    verified_wasm_store_t store,
    uint32_t inst_id,
    const uint8_t *export_name_ptr,
    size_t export_name_len,
    verified_wasm_val_t *out_val
);

size_t verified_wasm_store_memory_len(verified_wasm_store_t store, uint32_t inst_id);
int32_t verified_wasm_store_read_memory(
    verified_wasm_store_t store,
    uint32_t inst_id,
    uint32_t offset,
    uint8_t *dst_ptr,
    size_t len
);
int32_t verified_wasm_store_write_memory(
    verified_wasm_store_t store,
    uint32_t inst_id,
    uint32_t offset,
    const uint8_t *src_ptr,
    size_t len
);

/* Guest linear-memory read/write/length inspection. */
size_t verified_wasm_memory_len(verified_wasm_handle_t handle);

int32_t verified_wasm_read_memory(
    verified_wasm_handle_t handle,
    uint32_t offset,
    uint8_t *dst_ptr,
    size_t len
);

int32_t verified_wasm_write_memory(
    verified_wasm_handle_t handle,
    uint32_t offset,
    const uint8_t *src_ptr,
    size_t len
);

/* Inspect compiled x86-64 JIT machine-code byte length and copy bytes out for disassembler/model audit. */
size_t verified_wasm_jit_code_len(verified_wasm_handle_t handle);

int32_t verified_wasm_copy_jit_code(
    verified_wasm_handle_t handle,
    uint8_t *dst_ptr,
    size_t max_len
);

/* Runtime `/proc/self/maps` W^X self-audit: verifies live JIT pages are strictly `r-xp` and NEVER writable+executable. */
int32_t verified_wasm_wx_self_test(void);

/* Destroy instance and unmap W^X JIT pages. */
int32_t verified_wasm_destroy(verified_wasm_handle_t handle);

#ifdef __cplusplus
}
#endif

#endif /* VERIFIED_WASM_H */
