/*
 * VerifiedWasm Strict W^X Native x86-64 Code Runner, 8 GiB Hardware Guard-Page SFI Arena,
 * Stack-Nested Thread-Local SIGSEGV Trap Recovery & Canonical Guarded JitExecCtx (`Rbx`) Page.
 *
 * Enforces hardware invariants:
 *   1. Strict `W^X`: `mmap(PROT_READ | PROT_WRITE)` -> `memcpy` -> `mprotect(PROT_READ | PROT_EXEC)`
 *      (NEVER `PROT_WRITE | PROT_EXEC` at any instant; anchored to `X86User.Linux.Mm`).
 *   2. 8 GiB (`0x200000000ULL`) `PROT_NONE` virtual-address SFI arena per guest linear memory
 *      (pooled/reused with `MAP_FIXED` demand-zeroed reset), `PROT_READ | PROT_WRITE` on active
 *      guest pages and `PROT_NONE` across `[mem_len, 8 GiB)`, paired with stack-nested thread-local
 *      `sigaction(SIGSEGV)` + `sigsetjmp`/`siglongjmp` recovering deterministic `OutOfBoundsMemory` (3).
 *   3. Guarded `JitExecCtx` (`Rbx`) page: 12 KiB mapping (`[4 KiB PROT_NONE][4 KiB RW][4 KiB PROT_NONE]`)
 *      at canonical hint `0x0000500000000000ULL` (`(Rbx >> 40) == 0x50`).
 */
#define _GNU_SOURCE
#include <pthread.h>
#include <setjmp.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <ucontext.h>
#include <unistd.h>

#ifndef MAP_NORESERVE
#define MAP_NORESERVE 0
#endif

#define VW_SFI_ARENA_BYTES       0x200000000ULL /* 8 GiB virtual reservation (4 GiB mem + 4 GiB guard) */
#define VW_MAX_POOLED_ARENAS     12
#define VW_INIT_TRACKED_RX       256
#define VW_CTX_CANON_HINT_BASE   0x0000500000000000ULL
#define VW_CTX_CANON_STEP        0x0000000000100000ULL
#define VW_TRAP_OOB_MEMORY       3u

extern uint32_t verified_wasm_c20_jit_hostcall(
    uintptr_t ctx_addr,
    uint32_t op_id,
    uint64_t arg_a,
    uint64_t arg_b
);

typedef struct {
    uint8_t  *mem_base;         /* +0   */
    uint64_t  mem_len;          /* +8   */
    uint64_t *scratch_base;     /* +16  */
    uint64_t  fuel;             /* +24  */
    uint64_t  call_depth;       /* +32  */
    uint64_t  ret_val;          /* +40  */
    uint64_t  trap_code;        /* +48  */
    uint64_t *globals_base;     /* +56  */
    uint64_t  scratch_byte_cap; /* +64  */
    uint64_t  mem_cap_pages;    /* +72  */
    uint64_t  hostcall_fn;      /* +80  */
    uint64_t  hostcall_ctx;     /* +88  */
    uint64_t  saved_rsi;        /* +96  */
    uint64_t  saved_rbp;        /* +104 */
} jit_vm_ctx_t;

typedef struct {
    uint32_t trap_code;
    uint32_t has_value;
    uint64_t value_bits;
    uint32_t result_type;
    uint32_t _pad;
    uint64_t fuel_remaining;
    uint64_t fuel_consumed;
} c_receipt_t;

typedef struct {
    uint32_t val_type;
    uint32_t is_null;
    uint64_t lo;
    uint64_t hi;
} c_wasm_val_t;

typedef struct {
    uint32_t trap_code;
    uint32_t num_values;
    uint64_t fuel_remaining;
    uint64_t fuel_consumed;
} c_multi_receipt_t;

typedef struct {
    uintptr_t base;
    size_t    cap_rw_bytes;
    size_t    prot_rw_bytes;
    int       in_use;
} vw_sfi_arena_slot_t;

typedef struct {
    uintptr_t rx_base;
    size_t    code_len;
    size_t    map_len;
} vw_rx_region_t;

typedef struct vw_tls_jit_guard_s {
    volatile sig_atomic_t      active;
    uintptr_t                  jit_code_base;
    uintptr_t                  jit_code_end;
    uintptr_t                  mem_base;
    uint64_t                   mem_len;
    uint64_t                   mem_cap_bytes;
    int                        arena_slot_idx;
    jit_vm_ctx_t              *ctx_ptr;
    struct vw_tls_jit_guard_s *prev;
    sigjmp_buf                 jmp;
} vw_tls_jit_guard_t;

static pthread_mutex_t     g_arena_mu = PTHREAD_MUTEX_INITIALIZER;
static vw_sfi_arena_slot_t g_arenas[VW_MAX_POOLED_ARENAS];

static pthread_mutex_t     g_rx_mu = PTHREAD_MUTEX_INITIALIZER;
static vw_rx_region_t     *g_rx_regions = NULL;
static size_t              g_rx_regions_cap = 0;

static pthread_once_t      g_segv_once = PTHREAD_ONCE_INIT;
static struct sigaction    g_prev_segv_sa;
static pthread_key_t       g_tls_ctx_key;
static int                 g_tls_ctx_key_ready = 0;
static uint64_t            g_ctx_hint_seq = 0;

static __thread vw_tls_jit_guard_t *g_tls_guard_top = NULL;
static __thread jit_vm_ctx_t       *g_tls_ctx_page = NULL;

static size_t vw_page_size(void) {
    long ps = sysconf(_SC_PAGESIZE);
    return (ps > 0) ? (size_t)ps : 4096u;
}

static size_t round_page_len(size_t n) {
    size_t page = vw_page_size();
    size_t rem = n % page;
    return rem == 0 ? (n == 0 ? page : n) : (n + (page - rem));
}

static void vw_chain_prev_segv(int sig, siginfo_t *info, void *uctx) {
    if ((g_prev_segv_sa.sa_flags & SA_SIGINFO) && g_prev_segv_sa.sa_sigaction != NULL) {
        g_prev_segv_sa.sa_sigaction(sig, info, uctx);
        return;
    }
    if (g_prev_segv_sa.sa_handler != SIG_DFL && g_prev_segv_sa.sa_handler != SIG_IGN && g_prev_segv_sa.sa_handler != NULL) {
        g_prev_segv_sa.sa_handler(sig);
        return;
    }
    struct sigaction dflt;
    memset(&dflt, 0, sizeof(dflt));
    dflt.sa_handler = SIG_DFL;
    sigemptyset(&dflt.sa_mask);
    sigaction(SIGSEGV, &dflt, NULL);
    raise(SIGSEGV);
}

static void vw_segv_handler(int sig, siginfo_t *info, void *uctx_void) {
    vw_tls_jit_guard_t *g = g_tls_guard_top;
    if (g != NULL && g->active && info != NULL && uctx_void != NULL) {
        ucontext_t *uc = (ucontext_t *)uctx_void;
        uintptr_t rip = (uintptr_t)uc->uc_mcontext.gregs[REG_RIP];
        uintptr_t fault_addr = (uintptr_t)info->si_addr;
        uintptr_t mbase = g->mem_base;

        if (rip >= g->jit_code_base && rip < g->jit_code_end && mbase != 0 && fault_addr >= mbase) {
            uint64_t rel = (uint64_t)(fault_addr - mbase);
            if (rel < VW_SFI_ARENA_BYTES) {
                uint64_t cur_len = g->ctx_ptr ? g->ctx_ptr->mem_len : g->mem_len;
                if (cur_len > g->mem_cap_bytes) {
                    cur_len = g->mem_cap_bytes;
                }
                if (rel < cur_len) {
                    /* Dynamic JIT `memory.grow` demand-unprotect up to `cur_len <= mem_cap_bytes`. */
                    size_t target_rw = round_page_len((size_t)cur_len);
                    if (mprotect((void *)mbase, target_rw, PROT_READ | PROT_WRITE) == 0) {
                        int sidx = g->arena_slot_idx;
                        if (sidx >= 0 && sidx < VW_MAX_POOLED_ARENAS) {
                            g_arenas[sidx].prot_rw_bytes = target_rw;
                        }
                        return;
                    }
                }
                /* Deterministic hardware SFI `PROT_NONE` guard-page fault -> `OutOfBoundsMemory` (3). */
                g->active = 0;
                if (g->ctx_ptr != NULL) {
                    g->ctx_ptr->trap_code = VW_TRAP_OOB_MEMORY;
                }
                siglongjmp(g->jmp, (int)VW_TRAP_OOB_MEMORY);
            }
        }
    }
    vw_chain_prev_segv(sig, info, uctx_void);
}

static void vw_destroy_tls_guarded_ctx(void *ptr) {
    if (ptr != NULL) {
        size_t page = 4096u;
        uint8_t *base = (uint8_t *)ptr - page;
        munmap(base, 3u * page);
    }
}

static void vw_install_segv_handler_once(void) {
    if (pthread_key_create(&g_tls_ctx_key, vw_destroy_tls_guarded_ctx) == 0) {
        g_tls_ctx_key_ready = 1;
    }
    struct sigaction sa;
    memset(&sa, 0, sizeof(sa));
    sa.sa_sigaction = vw_segv_handler;
    sigemptyset(&sa.sa_mask);
    sa.sa_flags = SA_SIGINFO | SA_NODEFER;
    sigaction(SIGSEGV, &sa, &g_prev_segv_sa);
}

static jit_vm_ctx_t *vw_get_tls_guarded_ctx(void) {
    if (g_tls_ctx_page != NULL) {
        return g_tls_ctx_page;
    }
    size_t page = 4096u;
    size_t total = 3u * page; /* [4 KiB PROT_NONE][4 KiB RW JitExecCtx][4 KiB PROT_NONE] */
    void *mapped = MAP_FAILED;
    for (uint64_t attempt = 0; attempt < 64; ++attempt) {
        uint64_t seq = __atomic_fetch_add(&g_ctx_hint_seq, 1ULL, __ATOMIC_RELAXED);
        uintptr_t hint = (uintptr_t)(VW_CTX_CANON_HINT_BASE + (seq & 0xFFFu) * VW_CTX_CANON_STEP);
        void *p = mmap((void *)hint, total, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (p == MAP_FAILED) {
            continue;
        }
        if ((((uintptr_t)p + page) >> 40) == 0x50ULL) {
            mapped = p;
            break;
        }
        munmap(p, total);
    }
    if (mapped == MAP_FAILED) {
        mapped = mmap((void *)VW_CTX_CANON_HINT_BASE, total, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (mapped == MAP_FAILED) {
            return NULL;
        }
    }
    uint8_t *mid = (uint8_t *)mapped + page;
    if (mprotect(mid, page, PROT_READ | PROT_WRITE) != 0) {
        munmap(mapped, total);
        return NULL;
    }
    g_tls_ctx_page = (jit_vm_ctx_t *)mid;
    if (g_tls_ctx_key_ready) {
        pthread_setspecific(g_tls_ctx_key, mid);
    }
    return g_tls_ctx_page;
}

static void vw_ensure_arena_rw_locked(int idx, size_t needed_bytes) {
    vw_sfi_arena_slot_t *s = &g_arenas[idx];
    size_t aligned = (needed_bytes == 0) ? 0 : round_page_len(needed_bytes);
    if (aligned > s->cap_rw_bytes) {
        aligned = s->cap_rw_bytes;
    }
    if (aligned > s->prot_rw_bytes) {
        if (mprotect((void *)(s->base + s->prot_rw_bytes), aligned - s->prot_rw_bytes, PROT_READ | PROT_WRITE) == 0) {
            s->prot_rw_bytes = aligned;
        }
    }
}

static void vw_ensure_addr_range_rw(uintptr_t addr, size_t len) {
    if (addr == 0 || len == 0) {
        return;
    }
    pthread_mutex_lock(&g_arena_mu);
    for (int i = 0; i < VW_MAX_POOLED_ARENAS; ++i) {
        if (g_arenas[i].in_use && g_arenas[i].base != 0) {
            uintptr_t b = g_arenas[i].base;
            if (addr >= b && (uint64_t)(addr - b) < VW_SFI_ARENA_BYTES) {
                size_t end_off = (size_t)(addr - b) + len;
                if (end_off > g_arenas[i].prot_rw_bytes) {
                    vw_ensure_arena_rw_locked(i, end_off);
                }
                pthread_mutex_unlock(&g_arena_mu);
                return;
            }
        }
    }
    pthread_mutex_unlock(&g_arena_mu);
    /* Unpooled overflow arena: directly mprotect page-aligned span RW. */
    size_t page = vw_page_size();
    uintptr_t page_start = addr & ~(uintptr_t)(page - 1u);
    size_t span = round_page_len((size_t)(addr - page_start) + len);
    (void)mprotect((void *)page_start, span, PROT_READ | PROT_WRITE);
}

void vw_arena_ensure_rw(uintptr_t addr, size_t len) {
    vw_ensure_addr_range_rw(addr, len);
}

uintptr_t vw_arena_map_guarded(size_t rw_bytes, size_t *out_map_len) {
    if (!out_map_len) {
        return 0;
    }
    pthread_once(&g_segv_once, vw_install_segv_handler_once);

    size_t rw_aligned = (rw_bytes == 0) ? 0 : round_page_len(rw_bytes);
    if ((uint64_t)rw_aligned > 0x100000000ULL) {
        return 0;
    }

    pthread_mutex_lock(&g_arena_mu);
    int chosen = -1;
    for (int i = 0; i < VW_MAX_POOLED_ARENAS; ++i) {
        if (!g_arenas[i].in_use && g_arenas[i].base != 0) {
            chosen = i;
            break;
        }
    }
    if (chosen < 0) {
        for (int i = 0; i < VW_MAX_POOLED_ARENAS; ++i) {
            if (!g_arenas[i].in_use && g_arenas[i].base == 0) {
                void *p = mmap(
                    NULL,
                    (size_t)VW_SFI_ARENA_BYTES,
                    PROT_NONE,
                    MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE,
                    -1,
                    0
                );
                if (p == MAP_FAILED) {
                    pthread_mutex_unlock(&g_arena_mu);
                    return 0;
                }
                g_arenas[i].base = (uintptr_t)p;
                g_arenas[i].cap_rw_bytes = 0;
                g_arenas[i].prot_rw_bytes = 0;
                chosen = i;
                break;
            }
        }
    }

    if (chosen >= 0) {
        uintptr_t base = g_arenas[chosen].base;
        if (rw_aligned > 0) {
            if (mprotect((void *)base, rw_aligned, PROT_READ | PROT_WRITE) != 0) {
                pthread_mutex_unlock(&g_arena_mu);
                return 0;
            }
        }
        g_arenas[chosen].cap_rw_bytes = rw_aligned;
        g_arenas[chosen].prot_rw_bytes = rw_aligned;
        g_arenas[chosen].in_use = 1;
        pthread_mutex_unlock(&g_arena_mu);
        *out_map_len = (size_t)VW_SFI_ARENA_BYTES;
        return base;
    }
    pthread_mutex_unlock(&g_arena_mu);

    /* Fallback overflow 8 GiB reservation when > VW_MAX_POOLED_ARENAS arenas are live simultaneously. */
    void *p = mmap(
        NULL,
        (size_t)VW_SFI_ARENA_BYTES,
        PROT_NONE,
        MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE,
        -1,
        0
    );
    if (p == MAP_FAILED) {
        return 0;
    }
    if (rw_aligned > 0) {
        if (mprotect(p, rw_aligned, PROT_READ | PROT_WRITE) != 0) {
            munmap(p, (size_t)VW_SFI_ARENA_BYTES);
            return 0;
        }
    }
    *out_map_len = (size_t)VW_SFI_ARENA_BYTES;
    return (uintptr_t)p;
}

int32_t vw_arena_unmap(uintptr_t addr, size_t map_len) {
    if (addr == 0 || map_len == 0) {
        return 0;
    }
    pthread_mutex_lock(&g_arena_mu);
    for (int i = 0; i < VW_MAX_POOLED_ARENAS; ++i) {
        if (g_arenas[i].in_use && g_arenas[i].base == addr) {
            size_t dirty_len = g_arenas[i].prot_rw_bytes;
            if (g_arenas[i].cap_rw_bytes > dirty_len) {
                dirty_len = g_arenas[i].cap_rw_bytes;
            }
            if (dirty_len > 0) {
                /* Atomically discard dirty physical pages & restore demand-zeroed PROT_NONE inside the 8 GiB VMA. */
                void *r = mmap(
                    (void *)addr,
                    dirty_len,
                    PROT_NONE,
                    MAP_FIXED | MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE,
                    -1,
                    0
                );
                if (r == MAP_FAILED) {
                    munmap((void *)addr, (size_t)VW_SFI_ARENA_BYTES);
                    g_arenas[i].base = 0;
                }
            }
            g_arenas[i].cap_rw_bytes = 0;
            g_arenas[i].prot_rw_bytes = 0;
            g_arenas[i].in_use = 0;
            pthread_mutex_unlock(&g_arena_mu);
            return 0;
        }
    }
    pthread_mutex_unlock(&g_arena_mu);
    return munmap((void *)addr, map_len) == 0 ? 0 : -1;
}

void vw_arena_write_u64(uintptr_t base_addr, size_t slot_idx, uint64_t val) {
    if (base_addr != 0) {
        ((uint64_t *)base_addr)[slot_idx] = val;
    }
}

uint64_t vw_arena_read_u64(uintptr_t base_addr, size_t slot_idx) {
    if (base_addr == 0) {
        return 0;
    }
    return ((const uint64_t *)base_addr)[slot_idx];
}

int32_t vw_arena_copy(uintptr_t dst_addr, uintptr_t src_addr, size_t len) {
    if (len == 0) {
        return 0;
    }
    if (dst_addr == 0 || src_addr == 0) {
        return -1;
    }
    vw_ensure_addr_range_rw(dst_addr, len);
    vw_ensure_addr_range_rw(src_addr, len);
    memcpy((void *)dst_addr, (const void *)src_addr, len);
    return 0;
}

uintptr_t vw_wx_map_rx(const uint8_t *code_ptr, size_t code_len, size_t *out_map_len) {
    if (!code_ptr || code_len == 0 || !out_map_len) {
        return 0;
    }
    pthread_once(&g_segv_once, vw_install_segv_handler_once);

    size_t map_len = round_page_len(code_len);
    void *p = mmap(NULL, map_len, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED) {
        return 0;
    }
    memcpy(p, code_ptr, code_len);
    if (mprotect(p, map_len, PROT_READ | PROT_EXEC) != 0) {
        munmap(p, map_len);
        return 0;
    }
    __builtin___clear_cache((char *)p, (char *)p + code_len);

    pthread_mutex_lock(&g_rx_mu);
    size_t free_idx = g_rx_regions_cap;
    for (size_t i = 0; i < g_rx_regions_cap; ++i) {
        if (g_rx_regions[i].rx_base == 0) {
            free_idx = i;
            break;
        }
    }
    if (free_idx == g_rx_regions_cap) {
        size_t next_cap = (g_rx_regions_cap == 0) ? (size_t)VW_INIT_TRACKED_RX : (g_rx_regions_cap * 2u);
        vw_rx_region_t *grown = (vw_rx_region_t *)realloc(g_rx_regions, next_cap * sizeof(vw_rx_region_t));
        if (grown != NULL) {
            memset(grown + g_rx_regions_cap, 0, (next_cap - g_rx_regions_cap) * sizeof(vw_rx_region_t));
            g_rx_regions = grown;
            free_idx = g_rx_regions_cap;
            g_rx_regions_cap = next_cap;
        }
    }
    if (free_idx < g_rx_regions_cap) {
        g_rx_regions[free_idx].rx_base = (uintptr_t)p;
        g_rx_regions[free_idx].code_len = code_len;
        g_rx_regions[free_idx].map_len = map_len;
    }
    pthread_mutex_unlock(&g_rx_mu);

    *out_map_len = map_len;
    return (uintptr_t)p;
}

int32_t vw_wx_unmap(uintptr_t rx_addr, size_t map_len) {
    if (rx_addr == 0 || map_len == 0) {
        return 0;
    }
    pthread_mutex_lock(&g_rx_mu);
    for (size_t i = 0; i < g_rx_regions_cap; ++i) {
        if (g_rx_regions[i].rx_base == rx_addr) {
            g_rx_regions[i].rx_base = 0;
            g_rx_regions[i].code_len = 0;
            g_rx_regions[i].map_len = 0;
            break;
        }
    }
    pthread_mutex_unlock(&g_rx_mu);
    return munmap((void *)rx_addr, map_len) == 0 ? 0 : -1;
}

static size_t vw_lookup_rx_end(uintptr_t rx_addr) {
    size_t code_end = rx_addr + vw_page_size();
    pthread_mutex_lock(&g_rx_mu);
    for (size_t i = 0; i < g_rx_regions_cap; ++i) {
        if (g_rx_regions[i].rx_base == rx_addr) {
            code_end = rx_addr + g_rx_regions[i].code_len;
            break;
        }
    }
    pthread_mutex_unlock(&g_rx_mu);
    return code_end;
}

static int vw_prepare_guest_mem_guard(uintptr_t mem_base_addr, uint64_t mem_len, uint64_t mem_cap_bytes) {
    if (mem_base_addr == 0) {
        return -1;
    }
    int slot_idx = -1;
    size_t cap_aligned = (mem_cap_bytes == 0) ? 0 : round_page_len((size_t)mem_cap_bytes);
    if ((uint64_t)cap_aligned > 0x100000000ULL) {
        cap_aligned = (size_t)0x100000000ULL;
    }
    size_t desired_rw = (mem_len == 0) ? 0 : round_page_len((size_t)mem_len);
    if (desired_rw > cap_aligned) {
        desired_rw = cap_aligned;
    }
    pthread_mutex_lock(&g_arena_mu);
    for (int i = 0; i < VW_MAX_POOLED_ARENAS; ++i) {
        if (g_arenas[i].in_use && g_arenas[i].base == mem_base_addr) {
            slot_idx = i;
            if (desired_rw < g_arenas[i].prot_rw_bytes) {
                if (mprotect(
                    (void *)(mem_base_addr + desired_rw),
                    g_arenas[i].prot_rw_bytes - desired_rw,
                    PROT_NONE
                ) == 0) {
                    g_arenas[i].prot_rw_bytes = desired_rw;
                }
            } else if (desired_rw > g_arenas[i].prot_rw_bytes) {
                vw_ensure_arena_rw_locked(i, desired_rw);
            }
            break;
        }
    }
    pthread_mutex_unlock(&g_arena_mu);
    if (slot_idx < 0) {
        /* Unpooled overflow 8 GiB arena: still strictly enforce RW on [0, desired_rw) and PROT_NONE on [desired_rw, cap_aligned)! */
        if (desired_rw > 0) {
            (void)mprotect((void *)mem_base_addr, desired_rw, PROT_READ | PROT_WRITE);
        }
        if (cap_aligned > desired_rw) {
            (void)mprotect((void *)(mem_base_addr + desired_rw), cap_aligned - desired_rw, PROT_NONE);
        }
    }
    return slot_idx;
}

uint32_t vw_wx_invoke_c20(
    uintptr_t rx_addr,
    uint32_t entry_offset,
    uintptr_t mem_base_addr,
    uint64_t mem_len,
    uint64_t mem_cap_pages,
    uintptr_t scratch_base_addr,
    uint64_t scratch_byte_cap,
    uint64_t *globals_base,
    uint64_t hostcall_ctx,
    uint64_t initial_call_depth,
    uint64_t initial_fuel,
    uint64_t *out_ret_val,
    uint64_t *out_rem_fuel,
    uint64_t *out_new_mem_len
) {
    pthread_once(&g_segv_once, vw_install_segv_handler_once);

    jit_vm_ctx_t *ctx = vw_get_tls_guarded_ctx();
    if (ctx == NULL) {
        *out_ret_val = 0;
        *out_rem_fuel = initial_fuel;
        *out_new_mem_len = mem_len;
        return 8u;
    }

    int is_nested = (g_tls_guard_top != NULL);
    jit_vm_ctx_t saved_outer_ctx;
    if (is_nested) {
        saved_outer_ctx = *ctx;
    } else {
        /* Zero the entire 4 KiB guarded `JitExecCtx` (`Rbx`) page before every top-level call. */
        memset(ctx, 0, 4096u);
    }

    ctx->mem_base = (uint8_t *)mem_base_addr;
    ctx->mem_len = mem_len;
    ctx->scratch_base = (uint64_t *)scratch_base_addr;
    ctx->fuel = initial_fuel;
    ctx->call_depth = initial_call_depth;
    ctx->ret_val = 0;
    ctx->trap_code = 0;
    ctx->globals_base = globals_base;
    ctx->scratch_byte_cap = scratch_byte_cap;
    ctx->mem_cap_pages = mem_cap_pages;
    ctx->hostcall_fn = (uint64_t)(uintptr_t)&verified_wasm_c20_jit_hostcall;
    ctx->hostcall_ctx = hostcall_ctx;
    ctx->saved_rsi = 0;
    ctx->saved_rbp = 0;

    uint64_t mem_cap_bytes = mem_cap_pages * 65536ULL;
    int slot_idx = vw_prepare_guest_mem_guard(mem_base_addr, mem_len, mem_cap_bytes);
    uintptr_t code_end = vw_lookup_rx_end(rx_addr);

    vw_tls_jit_guard_t guard_frame;
    memset(&guard_frame, 0, sizeof(guard_frame));
    guard_frame.jit_code_base = rx_addr;
    guard_frame.jit_code_end = code_end;
    guard_frame.mem_base = mem_base_addr;
    guard_frame.mem_len = mem_len;
    guard_frame.mem_cap_bytes = mem_cap_bytes;
    guard_frame.arena_slot_idx = slot_idx;
    guard_frame.ctx_ptr = ctx;
    guard_frame.prev = g_tls_guard_top;
    g_tls_guard_top = &guard_frame;

    uint32_t trap = 0;
    int sig_rc = sigsetjmp(guard_frame.jmp, 1);
    if (sig_rc == 0) {
        guard_frame.active = 1;
        typedef uint32_t (*jit_entry_fn_t)(jit_vm_ctx_t *);
        jit_entry_fn_t fn = (jit_entry_fn_t)(rx_addr + (uintptr_t)entry_offset);
        trap = fn(ctx);
        guard_frame.active = 0;
    } else {
        guard_frame.active = 0;
        trap = (uint32_t)sig_rc;
    }

    g_tls_guard_top = guard_frame.prev;

    *out_ret_val = ctx->ret_val;
    *out_rem_fuel = ctx->fuel;
    *out_new_mem_len = ctx->mem_len;
    if (trap == 0 && ctx->trap_code != 0) {
        trap = (uint32_t)ctx->trap_code;
    }

    if (is_nested) {
        *ctx = saved_outer_ctx;
    }
    return trap;
}

uint32_t vw_wx_invoke(
    uintptr_t rx_addr,
    uint32_t entry_offset,
    uintptr_t mem_base_addr,
    uint64_t mem_len,
    uint64_t mem_cap_pages,
    uintptr_t scratch_base_addr,
    uint64_t scratch_byte_cap,
    uint64_t *globals_base,
    uint64_t initial_fuel,
    uint64_t *out_ret_val,
    uint64_t *out_rem_fuel,
    uint64_t *out_new_mem_len
) {
    return vw_wx_invoke_c20(
        rx_addr,
        entry_offset,
        mem_base_addr,
        mem_len,
        mem_cap_pages,
        scratch_base_addr,
        scratch_byte_cap,
        globals_base,
        0ULL,
        0ULL,
        initial_fuel,
        out_ret_val,
        out_rem_fuel,
        out_new_mem_len
    );
}

uint64_t vw_ctx_get_hostcall_ctx(uintptr_t ctx_addr) {
    return ctx_addr ? ((const jit_vm_ctx_t *)ctx_addr)->hostcall_ctx : 0;
}

uintptr_t vw_ctx_get_saved_rsi(uintptr_t ctx_addr) {
    return ctx_addr ? (uintptr_t)((const jit_vm_ctx_t *)ctx_addr)->saved_rsi : 0;
}

void vw_ctx_set_saved_rsi(uintptr_t ctx_addr, uintptr_t val) {
    if (ctx_addr) {
        ((jit_vm_ctx_t *)ctx_addr)->saved_rsi = (uint64_t)val;
    }
}

uint64_t vw_ctx_get_fuel(uintptr_t ctx_addr) {
    return ctx_addr ? ((const jit_vm_ctx_t *)ctx_addr)->fuel : 0;
}

void vw_ctx_set_fuel(uintptr_t ctx_addr, uint64_t val) {
    if (ctx_addr) {
        ((jit_vm_ctx_t *)ctx_addr)->fuel = val;
    }
}

uint64_t vw_ctx_get_call_depth(uintptr_t ctx_addr) {
    return ctx_addr ? ((const jit_vm_ctx_t *)ctx_addr)->call_depth : 0;
}

uintptr_t vw_ctx_get_mem_base(uintptr_t ctx_addr) {
    return ctx_addr ? (uintptr_t)((const jit_vm_ctx_t *)ctx_addr)->mem_base : 0;
}

uint64_t vw_ctx_get_mem_len(uintptr_t ctx_addr) {
    return ctx_addr ? ((const jit_vm_ctx_t *)ctx_addr)->mem_len : 0;
}

void vw_ctx_set_mem_len(uintptr_t ctx_addr, uint64_t val) {
    if (ctx_addr) {
        jit_vm_ctx_t *c = (jit_vm_ctx_t *)ctx_addr;
        c->mem_len = val;
        if (g_tls_guard_top != NULL && g_tls_guard_top->ctx_ptr == c) {
            g_tls_guard_top->mem_len = val;
        }
    }
}

void vw_ctx_set_trap_code(uintptr_t ctx_addr, uint32_t trap) {
    if (ctx_addr) {
        ((jit_vm_ctx_t *)ctx_addr)->trap_code = (uint64_t)trap;
    }
}

uintptr_t vw_ctx_get_scratch_base(uintptr_t ctx_addr) {
    return ctx_addr ? (uintptr_t)((const jit_vm_ctx_t *)ctx_addr)->scratch_base : 0;
}

uint64_t vw_ctx_get_scratch_cap(uintptr_t ctx_addr) {
    return ctx_addr ? ((const jit_vm_ctx_t *)ctx_addr)->scratch_byte_cap : 0;
}

uintptr_t vw_ctx_get_globals_base(uintptr_t ctx_addr) {
    return ctx_addr ? (uintptr_t)((const jit_vm_ctx_t *)ctx_addr)->globals_base : 0;
}

int32_t vw_wx_audit_proc_maps(void) {
    /* 1. Map `mov eax, 42; ret` (`B8 2A 00 00 00 C3`), audit `/proc/self/maps` permissions == `r-xp`, execute, unmap. */
    static const uint8_t probe[6] = { 0xB8, 0x2A, 0x00, 0x00, 0x00, 0xC3 };
    size_t map_len = 0;
    uintptr_t addr = vw_wx_map_rx(probe, sizeof(probe), &map_len);
    if (addr == 0) {
        return -1;
    }
    FILE *f = fopen("/proc/self/maps", "r");
    int found_rx_only = 0;
    int found_wx_violation = 0;
    if (f) {
        char line[512];
        while (fgets(line, sizeof(line), f)) {
            unsigned long lo = 0, hi = 0;
            char perms[8] = {0};
            if (sscanf(line, "%lx-%lx %7s", &lo, &hi, perms) == 3) {
                if ((uintptr_t)lo <= addr && addr < (uintptr_t)hi) {
                    if (strchr(perms, 'w') && strchr(perms, 'x')) {
                        found_wx_violation = 1;
                    } else if (strchr(perms, 'r') && strchr(perms, 'x') && !strchr(perms, 'w')) {
                        found_rx_only = 1;
                    }
                }
            }
        }
        fclose(f);
    }
    typedef uint32_t (*probe_fn_t)(void);
    uint32_t val = ((probe_fn_t)addr)();
    vw_wx_unmap(addr, map_len);
    if (found_wx_violation != 0) {
        return -2;
    }
    if (!found_rx_only || val != 42u) {
        return -3;
    }

    /* 2. Self-test 8 GiB `PROT_NONE` SFI arena + live hardware `SIGSEGV` -> `OutOfBoundsMemory` (3) trap recovery. */
    static const uint8_t sfi_oob_4gib_probe[] = {
        0x48, 0x8B, 0x17,
        0x48, 0xB9, 0x10, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
        0x8B, 0x04, 0x0A,
        0x48, 0x89, 0x47, 0x28,
        0x31, 0xC0,
        0xC3
    };
    static const uint8_t sfi_oob_page1_probe[] = {
        0x48, 0x8B, 0x17,
        0x8B, 0x82, 0x00, 0x00, 0x01, 0x00,
        0x48, 0x89, 0x47, 0x28,
        0x31, 0xC0,
        0xC3
    };

    size_t sfi_arena_len = 0;
    uintptr_t sfi_base = vw_arena_map_guarded(2u * 65536u, &sfi_arena_len);
    if (sfi_base == 0 || sfi_arena_len != (size_t)VW_SFI_ARENA_BYTES) {
        if (sfi_base != 0) vw_arena_unmap(sfi_base, sfi_arena_len);
        return -4;
    }

    size_t rx_len1 = 0, rx_len2 = 0;
    uintptr_t rx1 = vw_wx_map_rx(sfi_oob_4gib_probe, sizeof(sfi_oob_4gib_probe), &rx_len1);
    uintptr_t rx2 = vw_wx_map_rx(sfi_oob_page1_probe, sizeof(sfi_oob_page1_probe), &rx_len2);
    if (rx1 == 0 || rx2 == 0) {
        if (rx1 != 0) vw_wx_unmap(rx1, rx_len1);
        if (rx2 != 0) vw_wx_unmap(rx2, rx_len2);
        vw_arena_unmap(sfi_base, sfi_arena_len);
        return -5;
    }

    uint64_t ret_v = 0, rem_f = 0, new_ml = 0;
    uint32_t trap1 = vw_wx_invoke(rx1, 0, sfi_base, 65536ULL, 2ULL, 0, 0, NULL, 1000ULL, &ret_v, &rem_f, &new_ml);
    uint32_t trap2 = vw_wx_invoke(rx2, 0, sfi_base, 65536ULL, 2ULL, 0, 0, NULL, 1000ULL, &ret_v, &rem_f, &new_ml);

    uintptr_t held_bases[VW_MAX_POOLED_ARENAS + 2];
    size_t held_lens[VW_MAX_POOLED_ARENAS + 2];
    int held_cnt = 0;
    for (int hi = 0; hi < VW_MAX_POOLED_ARENAS + 2; ++hi) {
        size_t hl = 0;
        uintptr_t hb = vw_arena_map_guarded(2u * 65536u, &hl);
        if (hb == 0) {
            break;
        }
        held_bases[held_cnt] = hb;
        held_lens[held_cnt] = hl;
        ++held_cnt;
    }
    uint32_t trap_overflow = VW_TRAP_OOB_MEMORY;
    if (held_cnt > 0) {
        trap_overflow = vw_wx_invoke(
            rx2, 0, held_bases[held_cnt - 1], 65536ULL, 2ULL, 0, 0, NULL, 1000ULL, &ret_v, &rem_f, &new_ml
        );
    }
    for (int hi = held_cnt - 1; hi >= 0; --hi) {
        vw_arena_unmap(held_bases[hi], held_lens[hi]);
    }

    vw_wx_unmap(rx1, rx_len1);
    vw_wx_unmap(rx2, rx_len2);
    vw_arena_unmap(sfi_base, sfi_arena_len);

    if (trap1 != VW_TRAP_OOB_MEMORY || trap2 != VW_TRAP_OOB_MEMORY || trap_overflow != VW_TRAP_OOB_MEMORY) {
        return -6;
    }
    return 0;
}

int32_t vw_c_read_config(uintptr_t cfg_addr, uint32_t *out_floats, uint32_t *out_max_pages) {
    if (cfg_addr == 0) {
        *out_floats = 1;
        *out_max_pages = 256;
        return 0;
    }
    const uint32_t *p = (const uint32_t *)cfg_addr;
    *out_floats = p[0];
    *out_max_pages = p[1];
    return 0;
}

int32_t vw_c_copy_in_u8(uintptr_t src_addr, uint8_t *dst_ptr, size_t len) {
    if (len == 0) return 0;
    if (src_addr == 0 || !dst_ptr) return -1;
    vw_ensure_addr_range_rw(src_addr, len);
    memcpy(dst_ptr, (const void *)src_addr, len);
    return 0;
}

int32_t vw_c_copy_out_u8(const uint8_t *src_ptr, uintptr_t dst_addr, size_t len) {
    if (len == 0) return 0;
    if (!src_ptr || dst_addr == 0) return -1;
    vw_ensure_addr_range_rw(dst_addr, len);
    memcpy((void *)dst_addr, src_ptr, len);
    return 0;
}

int32_t vw_c_copy_in_u64(uintptr_t src_addr, uint64_t *dst_ptr, size_t count) {
    if (count == 0) return 0;
    if (src_addr == 0 || !dst_ptr) return -1;
    memcpy(dst_ptr, (const void *)src_addr, count * sizeof(uint64_t));
    return 0;
}

void vw_c_write_i32(uintptr_t out_addr, int32_t v) {
    if (out_addr != 0) {
        *((int32_t *)out_addr) = v;
    }
}

int32_t vw_c_write_receipt(
    uintptr_t out_addr,
    uint32_t trap_code,
    uint32_t has_value,
    uint64_t value_bits,
    uint32_t result_type,
    uint64_t fuel_remaining,
    uint64_t fuel_consumed
) {
    if (out_addr == 0) return -1;
    c_receipt_t *r = (c_receipt_t *)out_addr;
    r->trap_code = trap_code;
    r->has_value = has_value;
    r->value_bits = value_bits;
    r->result_type = result_type;
    r->_pad = 0;
    r->fuel_remaining = fuel_remaining;
    r->fuel_consumed = fuel_consumed;
    return 0;
}

int32_t vw_c_read_val(
    uintptr_t base_addr,
    size_t idx,
    uint32_t *out_val_type,
    uint32_t *out_is_null,
    uint64_t *out_lo,
    uint64_t *out_hi
) {
    if (base_addr == 0) return -1;
    const c_wasm_val_t *p = ((const c_wasm_val_t *)base_addr) + idx;
    *out_val_type = p->val_type;
    *out_is_null = p->is_null;
    *out_lo = p->lo;
    *out_hi = p->hi;
    return 0;
}

int32_t vw_c_write_val(
    uintptr_t base_addr,
    size_t idx,
    uint32_t val_type,
    uint32_t is_null,
    uint64_t lo,
    uint64_t hi
) {
    if (base_addr == 0) return -1;
    c_wasm_val_t *p = ((c_wasm_val_t *)base_addr) + idx;
    p->val_type = val_type;
    p->is_null = is_null;
    p->lo = lo;
    p->hi = hi;
    return 0;
}

int32_t vw_c_write_multi_receipt(
    uintptr_t out_addr,
    uint32_t trap_code,
    uint32_t num_values,
    uint64_t fuel_remaining,
    uint64_t fuel_consumed
) {
    if (out_addr == 0) return -1;
    c_multi_receipt_t *r = (c_multi_receipt_t *)out_addr;
    r->trap_code = trap_code;
    r->num_values = num_values;
    r->fuel_remaining = fuel_remaining;
    r->fuel_consumed = fuel_consumed;
    return 0;
}
