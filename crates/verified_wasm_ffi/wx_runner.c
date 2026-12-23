/*
 * Minimal Linux W^X Syscall, 8 GiB PROT_NONE SFI Guard-Arena, Thread-Local SIGSEGV Trap
 * Recovery & Indirect Entry Trampoline Shim (formally anchored to `X86User.Linux.Mm`).
 */
#define _GNU_SOURCE
#include <pthread.h>
#include <setjmp.h>
#include <signal.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <ucontext.h>
#include <unistd.h>

#ifndef MAP_NORESERVE
#define MAP_NORESERVE 0
#endif

#define VW_SFI_ARENA_BYTES     0x200000000ULL
#define VW_MAX_POOLED_ARENAS   12
#define VW_CTX_CANON_HINT_BASE 0x0000500000000000ULL
#define VW_CTX_CANON_STEP      0x0000000000100000ULL
#define VW_TRAP_OOB_MEMORY     3u

extern uint32_t verified_wasm_c20_jit_hostcall(
    uintptr_t ctx_addr, uint32_t op_id, uint64_t arg_a, uint64_t arg_b);

typedef struct {
    uint8_t *mem_base; uint64_t mem_len; uint64_t *scratch_base; uint64_t fuel;
    uint64_t call_depth; uint64_t ret_val; uint64_t trap_code; uint64_t *globals_base;
    uint64_t scratch_byte_cap; uint64_t mem_cap_pages; uint64_t hostcall_fn;
    uint64_t hostcall_ctx; uint64_t saved_rsi; uint64_t saved_rbp;
} jit_vm_ctx_t;

typedef struct { uintptr_t base; size_t cap_rw; size_t prot_rw; int in_use; } vw_arena_t;
typedef struct { uintptr_t rx_base; size_t code_len; size_t map_len; } vw_rx_t;
typedef struct vw_guard_s {
    volatile sig_atomic_t active;
    uintptr_t code_lo, code_hi, mem_base;
    uint64_t mem_len, mem_cap;
    int slot_idx;
    jit_vm_ctx_t *ctx;
    struct vw_guard_s *prev;
    sigjmp_buf jmp;
} vw_guard_t;

static pthread_mutex_t g_arena_mu = PTHREAD_MUTEX_INITIALIZER;
static vw_arena_t      g_arenas[VW_MAX_POOLED_ARENAS];
static pthread_mutex_t g_rx_mu = PTHREAD_MUTEX_INITIALIZER;
static vw_rx_t        *g_rx = NULL;
static size_t          g_rx_cap = 0;
static pthread_once_t  g_segv_once = PTHREAD_ONCE_INIT;
static struct sigaction g_prev_sa;
static pthread_key_t   g_ctx_key;
static int             g_ctx_key_ok = 0;
static uint64_t        g_ctx_seq = 0;
static __thread vw_guard_t   *g_tls_guard = NULL;
static __thread jit_vm_ctx_t *g_tls_ctx = NULL;

static size_t page_sz(void) {
    long ps = sysconf(_SC_PAGESIZE);
    return (ps > 0) ? (size_t)ps : 4096u;
}
static size_t align_pg(size_t n) {
    size_t p = page_sz(), r = n % p;
    return r == 0 ? (n == 0 ? p : n) : (n + (p - r));
}

static void vw_segv_handler(int sig, siginfo_t *info, void *uctx) {
    vw_guard_t *g = g_tls_guard;
    if (g && g->active && info && uctx) {
        uintptr_t rip = (uintptr_t)((ucontext_t *)uctx)->uc_mcontext.gregs[REG_RIP];
        uintptr_t fa = (uintptr_t)info->si_addr;
        if (rip >= g->code_lo && rip < g->code_hi && g->mem_base && fa >= g->mem_base) {
            uint64_t rel = (uint64_t)(fa - g->mem_base);
            if (rel < VW_SFI_ARENA_BYTES) {
                uint64_t cur = g->ctx ? g->ctx->mem_len : g->mem_len;
                if (cur > g->mem_cap) cur = g->mem_cap;
                if (rel < cur) {
                    size_t trw = align_pg((size_t)cur);
                    if (mprotect((void *)g->mem_base, trw, PROT_READ | PROT_WRITE) == 0) {
                        if (g->slot_idx >= 0 && g->slot_idx < VW_MAX_POOLED_ARENAS)
                            g_arenas[g->slot_idx].prot_rw = trw;
                        return;
                    }
                }
                g->active = 0;
                if (g->ctx) g->ctx->trap_code = VW_TRAP_OOB_MEMORY;
                siglongjmp(g->jmp, (int)VW_TRAP_OOB_MEMORY);
            }
        }
    }
    if ((g_prev_sa.sa_flags & SA_SIGINFO) && g_prev_sa.sa_sigaction) {
        g_prev_sa.sa_sigaction(sig, info, uctx);
    } else if (g_prev_sa.sa_handler != SIG_DFL && g_prev_sa.sa_handler != SIG_IGN && g_prev_sa.sa_handler) {
        g_prev_sa.sa_handler(sig);
    } else {
        struct sigaction d; memset(&d, 0, sizeof(d)); d.sa_handler = SIG_DFL;
        sigaction(SIGSEGV, &d, NULL); raise(SIGSEGV);
    }
}

static void vw_free_tls_ctx(void *p) { if (p) munmap((uint8_t *)p - 4096u, 12288u); }
static void vw_init_once(void) {
    if (pthread_key_create(&g_ctx_key, vw_free_tls_ctx) == 0) g_ctx_key_ok = 1;
    struct sigaction sa; memset(&sa, 0, sizeof(sa));
    sa.sa_sigaction = vw_segv_handler; sa.sa_flags = SA_SIGINFO | SA_NODEFER;
    sigemptyset(&sa.sa_mask);
    sigaction(SIGSEGV, &sa, &g_prev_sa);
}

static jit_vm_ctx_t *vw_tls_ctx(void) {
    if (g_tls_ctx) return g_tls_ctx;
    void *m = MAP_FAILED;
    for (uint64_t k = 0; k < 64; ++k) {
        uint64_t s = __atomic_fetch_add(&g_ctx_seq, 1ULL, __ATOMIC_RELAXED);
        uintptr_t h = (uintptr_t)(VW_CTX_CANON_HINT_BASE + (s & 0xFFFu) * VW_CTX_CANON_STEP);
        void *p = mmap((void *)h, 12288u, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (p != MAP_FAILED && ((((uintptr_t)p + 4096u) >> 40) == 0x50ULL)) { m = p; break; }
        if (p != MAP_FAILED) munmap(p, 12288u);
    }
    if (m == MAP_FAILED) m = mmap((void *)VW_CTX_CANON_HINT_BASE, 12288u, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (m == MAP_FAILED) return NULL;
    uint8_t *mid = (uint8_t *)m + 4096u;
    if (mprotect(mid, 4096u, PROT_READ | PROT_WRITE) != 0) { munmap(m, 12288u); return NULL; }
    g_tls_ctx = (jit_vm_ctx_t *)mid;
    if (g_ctx_key_ok) pthread_setspecific(g_ctx_key, mid);
    return g_tls_ctx;
}

static void vw_grow_slot_rw(int i, size_t need) {
    size_t a = need ? align_pg(need) : 0;
    if (a > g_arenas[i].cap_rw) a = g_arenas[i].cap_rw;
    if (a > g_arenas[i].prot_rw && mprotect((void *)(g_arenas[i].base + g_arenas[i].prot_rw), a - g_arenas[i].prot_rw, PROT_READ | PROT_WRITE) == 0)
        g_arenas[i].prot_rw = a;
}

void vw_arena_ensure_rw(uintptr_t addr, size_t len) {
    if (!addr || !len) return;
    pthread_mutex_lock(&g_arena_mu);
    for (int i = 0; i < VW_MAX_POOLED_ARENAS; ++i) {
        uintptr_t b = g_arenas[i].base;
        if (g_arenas[i].in_use && b && addr >= b && (uint64_t)(addr - b) < VW_SFI_ARENA_BYTES) {
            size_t end = (size_t)(addr - b) + len;
            if (end > g_arenas[i].prot_rw) vw_grow_slot_rw(i, end);
            pthread_mutex_unlock(&g_arena_mu);
            return;
        }
    }
    pthread_mutex_unlock(&g_arena_mu);
    size_t p = page_sz(); uintptr_t ps = addr & ~(uintptr_t)(p - 1u);
    (void)mprotect((void *)ps, align_pg((size_t)(addr - ps) + len), PROT_READ | PROT_WRITE);
}

uintptr_t vw_arena_map_guarded(size_t rw_bytes, size_t *out_map_len) {
    if (!out_map_len) return 0;
    pthread_once(&g_segv_once, vw_init_once);
    size_t rw = rw_bytes ? align_pg(rw_bytes) : 0;
    if ((uint64_t)rw > 0x100000000ULL) return 0;
    pthread_mutex_lock(&g_arena_mu);
    int c = -1;
    for (int i = 0; i < VW_MAX_POOLED_ARENAS; ++i) if (!g_arenas[i].in_use && g_arenas[i].base) { c = i; break; }
    if (c < 0) {
        for (int i = 0; i < VW_MAX_POOLED_ARENAS; ++i) if (!g_arenas[i].in_use && !g_arenas[i].base) {
            void *p = mmap(NULL, (size_t)VW_SFI_ARENA_BYTES, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, -1, 0);
            if (p == MAP_FAILED) { pthread_mutex_unlock(&g_arena_mu); return 0; }
            g_arenas[i].base = (uintptr_t)p; c = i; break;
        }
    }
    size_t init_rw = rw > (64ULL << 20) ? (16ULL << 20) : rw;
    if (c >= 0) {
        if (init_rw && mprotect((void *)g_arenas[c].base, init_rw, PROT_READ | PROT_WRITE) != 0) { pthread_mutex_unlock(&g_arena_mu); return 0; }
        g_arenas[c].cap_rw = rw; g_arenas[c].prot_rw = init_rw; g_arenas[c].in_use = 1;
        uintptr_t b = g_arenas[c].base; pthread_mutex_unlock(&g_arena_mu);
        *out_map_len = (size_t)VW_SFI_ARENA_BYTES; return b;
    }
    pthread_mutex_unlock(&g_arena_mu);
    void *p = mmap(NULL, (size_t)VW_SFI_ARENA_BYTES, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, -1, 0);
    if (p == MAP_FAILED) return 0;
    if (init_rw && mprotect(p, init_rw, PROT_READ | PROT_WRITE) != 0) { munmap(p, (size_t)VW_SFI_ARENA_BYTES); return 0; }
    *out_map_len = (size_t)VW_SFI_ARENA_BYTES;
    return (uintptr_t)p;
}

int32_t vw_arena_unmap(uintptr_t addr, size_t map_len) {
    if (!addr || !map_len) return 0;
    pthread_mutex_lock(&g_arena_mu);
    for (int i = 0; i < VW_MAX_POOLED_ARENAS; ++i) {
        if (g_arenas[i].in_use && g_arenas[i].base == addr) {
            size_t dirty = g_arenas[i].prot_rw;
            if (dirty && mmap((void *)addr, dirty, PROT_NONE, MAP_FIXED | MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, -1, 0) == MAP_FAILED) {
                munmap((void *)addr, (size_t)VW_SFI_ARENA_BYTES); g_arenas[i].base = 0;
            }
            g_arenas[i].cap_rw = g_arenas[i].prot_rw = 0; g_arenas[i].in_use = 0;
            pthread_mutex_unlock(&g_arena_mu); return 0;
        }
    }
    pthread_mutex_unlock(&g_arena_mu);
    return munmap((void *)addr, map_len) == 0 ? 0 : -1;
}

int32_t vw_arena_copy(uintptr_t dst, uintptr_t src, size_t len) {
    if (!len) return 0;
    if (!dst || !src) return -1;
    vw_arena_ensure_rw(dst, len); vw_arena_ensure_rw(src, len);
    memcpy((void *)dst, (const void *)src, len); return 0;
}
int32_t vw_c_copy_in_u8(uintptr_t src, uint8_t *dst, size_t len) {
    if (!len) return 0;
    if (!src || !dst) return -1;
    vw_arena_ensure_rw(src, len); memcpy(dst, (const void *)src, len); return 0;
}
int32_t vw_c_copy_out_u8(const uint8_t *src, uintptr_t dst, size_t len) {
    if (!len) return 0;
    if (!src || !dst) return -1;
    vw_arena_ensure_rw(dst, len); memcpy((void *)dst, src, len); return 0;
}

uintptr_t vw_wx_map_rx(const uint8_t *code_ptr, size_t code_len, size_t *out_map_len) {
    if (!code_ptr || !code_len || !out_map_len) return 0;
    pthread_once(&g_segv_once, vw_init_once);
    size_t ml = align_pg(code_len);
    void *p = mmap(NULL, ml, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED) return 0;
    memcpy(p, code_ptr, code_len);
    if (mprotect(p, ml, PROT_READ | PROT_EXEC) != 0) { munmap(p, ml); return 0; }
    __builtin___clear_cache((char *)p, (char *)p + code_len);
    pthread_mutex_lock(&g_rx_mu);
    size_t fi = g_rx_cap;
    for (size_t i = 0; i < g_rx_cap; ++i) if (!g_rx[i].rx_base) { fi = i; break; }
    if (fi == g_rx_cap) {
        size_t nc = g_rx_cap ? g_rx_cap * 2u : 256u;
        vw_rx_t *gr = (vw_rx_t *)realloc(g_rx, nc * sizeof(vw_rx_t));
        if (gr) { memset(gr + g_rx_cap, 0, (nc - g_rx_cap) * sizeof(vw_rx_t)); g_rx = gr; fi = g_rx_cap; g_rx_cap = nc; }
    }
    if (fi < g_rx_cap) { g_rx[fi].rx_base = (uintptr_t)p; g_rx[fi].code_len = code_len; g_rx[fi].map_len = ml; }
    pthread_mutex_unlock(&g_rx_mu);
    *out_map_len = ml;
    return (uintptr_t)p;
}

int32_t vw_wx_unmap(uintptr_t rx_addr, size_t map_len) {
    if (!rx_addr || !map_len) return 0;
    pthread_mutex_lock(&g_rx_mu);
    for (size_t i = 0; i < g_rx_cap; ++i) if (g_rx[i].rx_base == rx_addr) { g_rx[i].rx_base = 0; break; }
    pthread_mutex_unlock(&g_rx_mu);
    return munmap((void *)rx_addr, map_len) == 0 ? 0 : -1;
}

uint32_t vw_wx_invoke_c20(
    uintptr_t rx_addr, uint32_t entry_offset, uintptr_t mem_base_addr, uint64_t mem_len,
    uint64_t mem_cap_pages, uintptr_t scratch_base_addr, uint64_t scratch_byte_cap,
    uint64_t *globals_base, uint64_t hostcall_ctx, uint64_t initial_call_depth,
    uint64_t initial_fuel, uint64_t *out_ret_val, uint64_t *out_rem_fuel, uint64_t *out_new_mem_len
) {
    pthread_once(&g_segv_once, vw_init_once);
    jit_vm_ctx_t *ctx = vw_tls_ctx();
    if (!ctx) { *out_ret_val = 0; *out_rem_fuel = initial_fuel; *out_new_mem_len = mem_len; return 8u; }
    int nested = (g_tls_guard != NULL);
    jit_vm_ctx_t saved;
    if (nested) saved = *ctx; else memset(ctx, 0, 4096u);
    ctx->mem_base = (uint8_t *)mem_base_addr; ctx->mem_len = mem_len;
    ctx->scratch_base = (uint64_t *)scratch_base_addr; ctx->fuel = initial_fuel;
    ctx->call_depth = initial_call_depth; ctx->ret_val = 0; ctx->trap_code = 0;
    ctx->globals_base = globals_base; ctx->scratch_byte_cap = scratch_byte_cap;
    ctx->mem_cap_pages = mem_cap_pages;
    ctx->hostcall_fn = (uint64_t)(uintptr_t)&verified_wasm_c20_jit_hostcall;
    ctx->hostcall_ctx = hostcall_ctx; ctx->saved_rsi = 0; ctx->saved_rbp = 0;

    uint64_t cap_b = mem_cap_pages * 65536ULL;
    int slot = -1;
    if (mem_base_addr) {
        size_t ca = cap_b ? align_pg((size_t)(cap_b > 0x100000000ULL ? 0x100000000ULL : cap_b)) : 0;
        size_t dw = mem_len ? align_pg((size_t)mem_len) : 0;
        if (dw > ca) dw = ca;
        pthread_mutex_lock(&g_arena_mu);
        for (int i = 0; i < VW_MAX_POOLED_ARENAS; ++i) if (g_arenas[i].in_use && g_arenas[i].base == mem_base_addr) {
            slot = i;
            if (dw < g_arenas[i].prot_rw && mprotect((void *)(mem_base_addr + dw), g_arenas[i].prot_rw - dw, PROT_NONE) == 0)
                g_arenas[i].prot_rw = dw;
            else if (dw > g_arenas[i].prot_rw) vw_grow_slot_rw(i, dw);
            break;
        }
        pthread_mutex_unlock(&g_arena_mu);
        if (slot < 0) {
            if (dw) (void)mprotect((void *)mem_base_addr, dw, PROT_READ | PROT_WRITE);
            if (ca > dw) (void)mprotect((void *)(mem_base_addr + dw), ca - dw, PROT_NONE);
        }
    }
    uintptr_t code_hi = rx_addr + page_sz();
    pthread_mutex_lock(&g_rx_mu);
    for (size_t i = 0; i < g_rx_cap; ++i) if (g_rx[i].rx_base == rx_addr) { code_hi = rx_addr + g_rx[i].code_len; break; }
    pthread_mutex_unlock(&g_rx_mu);

    vw_guard_t gf; memset(&gf, 0, sizeof(gf));
    gf.code_lo = rx_addr; gf.code_hi = code_hi; gf.mem_base = mem_base_addr;
    gf.mem_len = mem_len; gf.mem_cap = cap_b; gf.slot_idx = slot;
    gf.ctx = ctx; gf.prev = g_tls_guard; g_tls_guard = &gf;

    uint32_t trap = 0;
    int rc = sigsetjmp(gf.jmp, 1);
    if (rc == 0) {
        gf.active = 1;
        trap = ((uint32_t (*)(jit_vm_ctx_t *))(rx_addr + (uintptr_t)entry_offset))(ctx);
        gf.active = 0;
    } else {
        gf.active = 0; trap = (uint32_t)rc;
    }
    g_tls_guard = gf.prev;
    *out_ret_val = ctx->ret_val; *out_rem_fuel = ctx->fuel; *out_new_mem_len = ctx->mem_len;
    if (!trap && ctx->trap_code) trap = (uint32_t)ctx->trap_code;
    if (nested) *ctx = saved;
    return trap;
}

uint32_t vw_wx_call_probe0(uintptr_t rx_addr) { return ((uint32_t (*)(void))rx_addr)(); }
void vw_ctx_set_mem_len(uintptr_t ctx_addr, uint64_t val) {
    if (ctx_addr) {
        jit_vm_ctx_t *c = (jit_vm_ctx_t *)ctx_addr;
        c->mem_len = val;
        if (g_tls_guard && g_tls_guard->ctx == c) g_tls_guard->mem_len = val;
    }
}
uint32_t vw_mem_read_u32(uintptr_t addr) { return addr ? *(const uint32_t *)addr : 0; }
void vw_mem_write_u32(uintptr_t addr, uint32_t v) { if (addr) *(uint32_t *)addr = v; }
uint64_t vw_mem_read_u64(uintptr_t addr) { return addr ? *(const uint64_t *)addr : 0; }
void vw_mem_write_u64(uintptr_t addr, uint64_t v) { if (addr) *(uint64_t *)addr = v; }
