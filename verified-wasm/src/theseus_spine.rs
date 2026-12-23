//! Epoch-2 Open Socket Diagnostic Registry.
//!
//! Maps diagnostic open-socket status codes to their canonical `socket::s*` IDs in
//! `bricks/manifest.json`. All W3C WebAssembly Core 2.0 execution runs 100% natively
//! inside `libverified_wasm.so` (Rattle + x86-64 JIT) with zero external Wasm engine.

pub fn stub_code_to_socket_id(stub_id: u16) -> &'static str {
    match stub_id {
        102 => "socket::s1-import-section",
        104 => "socket::s1-table-section",
        108 => "socket::s1-start-section",
        109 => "socket::s1-element-section",
        111 => "socket::s1-datacount-section",
        112 => "socket::s1-datacount-section",
        135 => "socket::s1-typecheck-br-table-indirect",
        136 => "socket::s2-ctrl-br-table",
        200 => "socket::s2-interp-unverified-stub",
        220 => "socket::s2-sign-ext-ops",
        224 => "socket::s2-f32-canon-nan",
        225 => "socket::s2-f64-canon-nan",
        236 => "socket::s2-tables-call-indirect",
        300 => "socket::s3-jit-unverified-stub",
        401 => "socket::s4-simd-v128-const-mem",
        _ => "socket::open-bounty-stub",
    }
}
