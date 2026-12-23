//! Dynamic C-ABI Loader for `libverified_wasm.so` (`include/verified_wasm.h`).
//! Resolves `libverified_wasm.so` from `VERIFIED_WASM_LIB_PATH`, `<repo>/lib/libverified_wasm.so`,
//! or `<repo>/bazel-bin/crates/verified_wasm_ffi/libverified_wasm.so`.

use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CConfig {
    pub wasm_floats_enabled: u32,
    pub max_memory_pages: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CReceipt {
    pub trap_code: u32,
    pub has_value: u32,
    pub value_bits: u64,
    pub result_type: u32,
    pub _pad: u32,
    pub fuel_remaining: u64,
    pub fuel_consumed: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CVal {
    pub val_type: u32,
    pub is_null: u32,
    pub lo: u64,
    pub hi: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CMultiReceipt {
    pub trap_code: u32,
    pub num_values: u32,
    pub fuel_remaining: u64,
    pub fuel_consumed: u64,
}

pub struct VerifiedWasmLib {
    pub path: PathBuf,
    pub validate: unsafe extern "C" fn(*const u8, usize, *const CConfig) -> i32,
    pub instantiate: unsafe extern "C" fn(*const u8, usize, *const CConfig, *mut i32) -> u64,
    pub call_metered:
        unsafe extern "C" fn(u64, *const u8, usize, *const u64, usize, u64, *mut CReceipt) -> i32,
    pub call_jit_metered:
        unsafe extern "C" fn(u64, *const u8, usize, *const u64, usize, u64, *mut CReceipt) -> i32,
    pub call_multi_metered: unsafe extern "C" fn(
        u64,
        u32,
        *const u8,
        usize,
        *const CVal,
        usize,
        u64,
        *mut CVal,
        usize,
        *mut CMultiReceipt,
    ) -> i32,
    pub get_global: unsafe extern "C" fn(u64, *const u8, usize, *mut CVal) -> i32,
    pub store_new: unsafe extern "C" fn(u32) -> u64,
    pub store_destroy: unsafe extern "C" fn(u64) -> i32,
    pub store_instantiate:
        unsafe extern "C" fn(u64, *const u8, usize, *const CConfig, *mut i32) -> i32,
    pub store_register: unsafe extern "C" fn(u64, *const u8, usize, u32) -> i32,
    pub store_call_multi_metered: unsafe extern "C" fn(
        u64,
        u32,
        u32,
        *const u8,
        usize,
        *const CVal,
        usize,
        u64,
        *mut CVal,
        usize,
        *mut CMultiReceipt,
    ) -> i32,
    pub store_get_global: unsafe extern "C" fn(u64, u32, *const u8, usize, *mut CVal) -> i32,
    pub store_memory_len: unsafe extern "C" fn(u64, u32) -> usize,
    pub store_read_memory: unsafe extern "C" fn(u64, u32, u32, *mut u8, usize) -> i32,
    pub store_write_memory: unsafe extern "C" fn(u64, u32, u32, *const u8, usize) -> i32,
    pub memory_len: unsafe extern "C" fn(u64) -> usize,
    pub read_memory: unsafe extern "C" fn(u64, u32, *mut u8, usize) -> i32,
    pub write_memory: unsafe extern "C" fn(u64, u32, *const u8, usize) -> i32,
    pub jit_code_len: unsafe extern "C" fn(u64) -> usize,
    pub copy_jit_code: unsafe extern "C" fn(u64, *mut u8, usize) -> i32,
    pub wx_self_test: unsafe extern "C" fn() -> i32,
    pub destroy: unsafe extern "C" fn(u64) -> i32,
}

unsafe impl Send for VerifiedWasmLib {}
unsafe impl Sync for VerifiedWasmLib {}

static LIB: OnceLock<Result<VerifiedWasmLib, String>> = OnceLock::new();

fn candidate_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(p) = std::env::var("VERIFIED_WASM_LIB_PATH") {
        if !p.is_empty() {
            out.push(PathBuf::from(p));
        }
    }
    if let Ok(dir) = std::env::var("VERIFIED_WASM_LIB_DIR") {
        if !dir.is_empty() {
            out.push(PathBuf::from(dir).join("libverified_wasm.so"));
        }
    }
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(repo_root) = manifest_dir.parent() {
        out.push(repo_root.join("lib/libverified_wasm.so"));
        out.push(repo_root.join("bazel-bin/crates/verified_wasm_ffi/libverified_wasm.so"));
    }
    out.push(PathBuf::from("lib/libverified_wasm.so"));
    out.push(PathBuf::from("/opt/verified-wasm/lib/libverified_wasm.so"));
    if let Some(prebuilt) = crate::PREBUILT_SO_PATH {
        if !prebuilt.is_empty() {
            out.push(PathBuf::from(prebuilt));
        }
    }
    out
}

unsafe fn load_sym<T: Copy>(handle: *mut libc::c_void, name: &str) -> Result<T, String> {
    let c_name = CString::new(name).map_err(|e| e.to_string())?;
    let sym = libc::dlsym(handle, c_name.as_ptr());
    if sym.is_null() {
        return Err(format!("missing symbol `{name}` in libverified_wasm.so"));
    }
    Ok(std::mem::transmute_copy(&sym))
}

pub fn get_lib() -> Result<&'static VerifiedWasmLib, String> {
    LIB.get_or_init(|| {
        let candidates = candidate_paths();
        let found = candidates
            .iter()
            .find(|p| p.exists())
            .cloned()
            .ok_or_else(|| {
                format!(
                    "libverified_wasm.so not found in candidates: {:?}",
                    candidates
                )
            })?;
        let c_path =
            CString::new(found.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        unsafe {
            let handle = libc::dlopen(c_path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if handle.is_null() {
                let err_ptr = libc::dlerror();
                let msg = if err_ptr.is_null() {
                    "unknown dlopen error".to_string()
                } else {
                    std::ffi::CStr::from_ptr(err_ptr)
                        .to_string_lossy()
                        .into_owned()
                };
                return Err(format!("dlopen({}) failed: {msg}", found.display()));
            }
            let lib = VerifiedWasmLib {
                path: found,
                validate: load_sym(handle, "verified_wasm_validate")?,
                instantiate: load_sym(handle, "verified_wasm_instantiate")?,
                call_metered: load_sym(handle, "verified_wasm_call_metered")?,
                call_jit_metered: load_sym(handle, "verified_wasm_call_jit_metered")?,
                call_multi_metered: load_sym(handle, "verified_wasm_call_multi_metered")?,
                get_global: load_sym(handle, "verified_wasm_get_global")?,
                store_new: load_sym(handle, "verified_wasm_store_new")?,
                store_destroy: load_sym(handle, "verified_wasm_store_destroy")?,
                store_instantiate: load_sym(handle, "verified_wasm_store_instantiate")?,
                store_register: load_sym(handle, "verified_wasm_store_register")?,
                store_call_multi_metered: load_sym(
                    handle,
                    "verified_wasm_store_call_multi_metered",
                )?,
                store_get_global: load_sym(handle, "verified_wasm_store_get_global")?,
                store_memory_len: load_sym(handle, "verified_wasm_store_memory_len")?,
                store_read_memory: load_sym(handle, "verified_wasm_store_read_memory")?,
                store_write_memory: load_sym(handle, "verified_wasm_store_write_memory")?,
                memory_len: load_sym(handle, "verified_wasm_memory_len")?,
                read_memory: load_sym(handle, "verified_wasm_read_memory")?,
                write_memory: load_sym(handle, "verified_wasm_write_memory")?,
                jit_code_len: load_sym(handle, "verified_wasm_jit_code_len")?,
                copy_jit_code: load_sym(handle, "verified_wasm_copy_jit_code")?,
                wx_self_test: load_sym(handle, "verified_wasm_wx_self_test")?,
                destroy: load_sym(handle, "verified_wasm_destroy")?,
            };
            let wx_rc = (lib.wx_self_test)();
            if wx_rc != 0 {
                return Err(format!("W^X runtime /proc/self/maps audit failed (rc={wx_rc})"));
            }
            Ok(lib)
        }
    })
    .as_ref()
    .map_err(|e| e.clone())
}
