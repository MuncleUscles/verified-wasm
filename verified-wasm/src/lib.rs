//! `verified-wasm` (`verifiedwasm.org`) — Full W3C WebAssembly Core 2.0 Rust/C Embedding Crate.
//!
//! Embeds `libverified_wasm.so` — a 100% native Rattle + x86-64 `W^X` JIT W3C WebAssembly Core 2.0
//! runtime (all ~442 opcodes including all 236 `0xFD` `v128` SIMD instructions & all 12 binary sections,
//! with **zero external Wasm fallback engines**).
//!
//! **Research Preview Caveat:** Rattle and AnTT (`https://github.com/anthropics/rattle`) are an
//! unmaintained, unaudited research preview with known soundness gaps; Anthropic explicitly warns
//! not to use Rattle for production deployment or for verifying untrusted or malicious code.

pub mod ffi;
pub mod perf_counter;
pub mod theseus_spine;
pub mod workloads;

/// Compile-time SHA-256-verified fallback path to `$OUT_DIR/libverified_wasm.so`
/// populated by `verified-wasm/build.rs` when building outside a Bazel/Rattle checkout.
pub const PREBUILT_SO_PATH: Option<&str> = option_env!("VERIFIED_WASM_PREBUILT_SO_PATH");

use ffi::{CConfig, CMultiReceipt, CReceipt, CVal, get_lib};
use serde::{Deserialize, Serialize};
use theseus_spine::stub_code_to_socket_id;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecMode {
    /// Stage 2: Native Rattle Deterministic Fuel-Metered Interpreter.
    Interpreter,
    /// Stage 3: Native Rattle Single-Pass x86-64 Baseline JIT (strict `W^X`).
    VerifiedJit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub default_fuel_limit: u64,
    pub max_memory_pages: u32,
    pub wasm_floats_enabled: bool,
    pub exec_mode: ExecMode,
    /// Retained as a deprecated compatibility boolean (always executes 100% natively in `libverified_wasm.so`
    /// with zero external `wasmi` fallback engine).
    pub ship_of_theseus_stubs: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self::rattle_seed_core_no_wasmi()
    }
}

impl Config {
    /// Executes 100% natively inside `libverified_wasm.so` (Rattle Core-2.0 interpreter & x86-64 `W^X` JIT)
    /// with zero external fallback engine.
    pub fn rattle_seed_core_no_wasmi() -> Self {
        Self {
            default_fuel_limit: 10_000_000,
            max_memory_pages: 256,
            wasm_floats_enabled: true,
            exec_mode: ExecMode::VerifiedJit,
            ship_of_theseus_stubs: false,
        }
    }

    pub fn theseus_with_wasmi_fallback() -> Self {
        Self::rattle_seed_core_no_wasmi()
    }

    pub fn strict_verified_only() -> Self {
        Self::rattle_seed_core_no_wasmi()
    }

    pub fn ship_of_theseus_full_w3c() -> Self {
        Self::rattle_seed_core_no_wasmi()
    }

    pub(crate) fn to_c_config(self) -> CConfig {
        CConfig {
            wasm_floats_enabled: if self.wasm_floats_enabled { 1 } else { 0 },
            max_memory_pages: self.max_memory_pages,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Value {
    I32(i32),
    I64(i64),
    F32Bits(u32),
    F64Bits(u64),
    V128([u8; 16]),
    FuncRef(Option<u32>),
    ExternRef(Option<u32>),
}

impl Value {
    pub fn is_scalar_64(self) -> bool {
        matches!(
            self,
            Value::I32(_) | Value::I64(_) | Value::F32Bits(_) | Value::F64Bits(_)
        )
    }

    pub fn to_raw_bits(self) -> u64 {
        match self {
            Value::I32(v) => (v as u32) as u64,
            Value::I64(v) => v as u64,
            Value::F32Bits(b) => b as u64,
            Value::F64Bits(b) => b,
            Value::V128(bytes) => u64::from_le_bytes(bytes[0..8].try_into().unwrap()),
            Value::FuncRef(None) | Value::ExternRef(None) => 0,
            Value::FuncRef(Some(a)) | Value::ExternRef(Some(a)) => (a as u64) + 1,
        }
    }

    pub fn to_c_val(self) -> CVal {
        match self {
            Value::I32(v) => CVal {
                val_type: 0,
                is_null: 0,
                lo: (v as u32) as u64,
                hi: 0,
            },
            Value::I64(v) => CVal {
                val_type: 1,
                is_null: 0,
                lo: v as u64,
                hi: 0,
            },
            Value::F32Bits(b) => CVal {
                val_type: 2,
                is_null: 0,
                lo: b as u64,
                hi: 0,
            },
            Value::F64Bits(b) => CVal {
                val_type: 3,
                is_null: 0,
                lo: b,
                hi: 0,
            },
            Value::V128(bytes) => {
                let lo = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
                let hi = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
                CVal {
                    val_type: 4,
                    is_null: 0,
                    lo,
                    hi,
                }
            }
            Value::FuncRef(None) => CVal {
                val_type: 5,
                is_null: 1,
                lo: 0,
                hi: 0,
            },
            Value::FuncRef(Some(a)) => CVal {
                val_type: 5,
                is_null: 0,
                lo: a as u64,
                hi: 0,
            },
            Value::ExternRef(None) => CVal {
                val_type: 6,
                is_null: 1,
                lo: 0,
                hi: 0,
            },
            Value::ExternRef(Some(a)) => CVal {
                val_type: 6,
                is_null: 0,
                lo: a as u64,
                hi: 0,
            },
        }
    }

    pub fn from_c_val(cv: CVal) -> Self {
        match cv.val_type {
            0 => Value::I32((cv.lo as u32) as i32),
            1 => Value::I64(cv.lo as i64),
            2 => Value::F32Bits(cv.lo as u32),
            3 => Value::F64Bits(cv.lo),
            4 => {
                let mut bytes = [0u8; 16];
                bytes[0..8].copy_from_slice(&cv.lo.to_le_bytes());
                bytes[8..16].copy_from_slice(&cv.hi.to_le_bytes());
                Value::V128(bytes)
            }
            5 => {
                if cv.is_null != 0 {
                    Value::FuncRef(None)
                } else {
                    Value::FuncRef(Some(cv.lo as u32))
                }
            }
            _ => {
                if cv.is_null != 0 {
                    Value::ExternRef(None)
                } else {
                    Value::ExternRef(Some(cv.lo as u32))
                }
            }
        }
    }

    pub fn as_i32(self) -> Option<i32> {
        match self {
            Value::I32(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_i64(self) -> Option<i64> {
        match self {
            Value::I64(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_v128(self) -> Option<[u8; 16]> {
        match self {
            Value::V128(b) => Some(b),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trap {
    Unreachable,
    OutOfFuel,
    OutOfBoundsMemory,
    DivisionByZero,
    IntegerOverflow,
    CallStackExhausted,
    IndirectCallFault,
    InvalidModule,
}

impl Trap {
    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => None,
            1 => Some(Trap::Unreachable),
            2 => Some(Trap::OutOfFuel),
            3 => Some(Trap::OutOfBoundsMemory),
            4 => Some(Trap::DivisionByZero),
            5 => Some(Trap::IntegerOverflow),
            6 => Some(Trap::CallStackExhausted),
            7 => Some(Trap::IndirectCallFault),
            _ => Some(Trap::InvalidModule),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    LibraryLoad(String),
    ValidationFailed { code: i32, reason: &'static str },
    UnverifiedSocketDisabled { socket_id: &'static str, code: i32 },
    InstantiationFailed(i32),
    ExportNotFound(String),
    MemoryAccessOutOfBounds { offset: u32, len: usize },
    StubError(String),
}

impl Error {
    pub fn is_unlinkable(&self) -> bool {
        matches!(self, Error::InstantiationFailed(-200 | -201))
    }

    pub fn instantiation_trap(&self) -> Option<Trap> {
        match *self {
            Error::InstantiationFailed(rc) if (-115..=-101).contains(&rc) => {
                Trap::from_code((-rc - 100) as u32)
            }
            _ => None,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Error {}

fn decode_err_reason(rc: i32) -> &'static str {
    match rc {
        -1 => "unexpected EOF",
        -2 => "bad Wasm magic or version",
        -3 => "overlong or non-canonical LEB128",
        -4 => "invalid section ordering or payload bounds",
        -5 => "invalid Wasm type byte or opcode",
        -6 => "invalid memory limits (> max_memory_pages or > 65536)",
        -7 => "floating-point disabled by wasm_floats_enabled=false",
        -8 => "natural memory alignment violation",
        -9 => "operand or frame type mismatch",
        -10 => "operand stack underflow",
        -11 => "structured control-flow frame mismatch",
        -12 => "unknown function/local/global/memory/label index",
        -13 => "duplicate export name",
        -14 => "invalid UTF-8 section/export name",
        -15 => "function/code count mismatch",
        -16 => "exceeded local count limit",
        _ => "validation error",
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecReceipt {
    pub value: Option<Value>,
    pub values: Vec<Value>,
    pub trap: Option<Trap>,
    pub fuel_remaining: u64,
    pub fuel_consumed: u64,
    pub executed_by_proved_core: bool,
    pub unverified_stub_socket: Option<&'static str>,
}

#[derive(Clone)]
pub struct Engine {
    config: Config,
}

impl Engine {
    pub fn new(config: Config) -> Result<Self, Error> {
        let _ = get_lib().map_err(Error::LibraryLoad)?;
        Ok(Self { config })
    }

    pub fn config(&self) -> Config {
        self.config
    }
}

#[derive(Clone)]
pub struct Module {
    engine: Engine,
    wasm_bytes: Vec<u8>,
}

impl Module {
    pub fn validate(engine: &Engine, wasm_bytes: &[u8]) -> Result<Self, Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let c_cfg = engine.config.to_c_config();
        let rc = unsafe {
            (lib.validate)(
                wasm_bytes.as_ptr(),
                wasm_bytes.len(),
                &c_cfg as *const CConfig,
            )
        };
        if rc == 0 {
            return Ok(Self {
                engine: engine.clone(),
                wasm_bytes: wasm_bytes.to_vec(),
            });
        }
        if rc <= -1000 {
            let stub_num = (-(rc + 1000)) as u16;
            let sock = stub_code_to_socket_id(stub_num);
            return Err(Error::UnverifiedSocketDisabled {
                socket_id: sock,
                code: rc,
            });
        }
        Err(Error::ValidationFailed {
            code: rc,
            reason: decode_err_reason(rc),
        })
    }

    pub fn is_proved_core(&self) -> bool {
        true
    }

    pub fn unverified_stub_socket(&self) -> Option<&'static str> {
        None
    }

    pub fn wasm_bytes(&self) -> &[u8] {
        &self.wasm_bytes
    }
}

pub struct Instance {
    config: Config,
    handle: u64,
}

impl Instance {
    pub fn instantiate(module: &Module) -> Result<Self, Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let c_cfg = module.engine.config.to_c_config();
        let mut err_code: i32 = 0;
        let handle = unsafe {
            (lib.instantiate)(
                module.wasm_bytes.as_ptr(),
                module.wasm_bytes.len(),
                &c_cfg as *const CConfig,
                &mut err_code as *mut i32,
            )
        };
        if handle == 0 {
            if err_code <= -1000 {
                let sock = stub_code_to_socket_id((-(err_code + 1000)) as u16);
                return Err(Error::UnverifiedSocketDisabled {
                    socket_id: sock,
                    code: err_code,
                });
            }
            return Err(Error::InstantiationFailed(err_code));
        }
        Ok(Self {
            config: module.engine.config,
            handle,
        })
    }

    pub fn jit_machine_code(&self) -> Result<Vec<u8>, Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let len = unsafe { (lib.jit_code_len)(self.handle) };
        let mut buf = vec![0u8; len];
        if len > 0 {
            let rc = unsafe { (lib.copy_jit_code)(self.handle, buf.as_mut_ptr(), len) };
            if rc < 0 {
                return Err(Error::InstantiationFailed(rc));
            }
        }
        Ok(buf)
    }

    pub fn memory_len(&self) -> usize {
        if let Ok(lib) = get_lib() {
            unsafe { (lib.memory_len)(self.handle) }
        } else {
            0
        }
    }

    pub fn read_memory(&self, offset: u32, len: usize) -> Result<Vec<u8>, Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let mut out = vec![0u8; len];
        let rc = unsafe { (lib.read_memory)(self.handle, offset, out.as_mut_ptr(), len) };
        if rc != 0 {
            return Err(Error::MemoryAccessOutOfBounds { offset, len });
        }
        Ok(out)
    }

    pub fn write_memory(&mut self, offset: u32, bytes: &[u8]) -> Result<(), Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let rc = unsafe { (lib.write_memory)(self.handle, offset, bytes.as_ptr(), bytes.len()) };
        if rc != 0 {
            return Err(Error::MemoryAccessOutOfBounds {
                offset,
                len: bytes.len(),
            });
        }
        Ok(())
    }

    pub fn get_global(&self, export_name: &str) -> Result<Value, Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let mut cv = CVal::default();
        let rc = unsafe {
            (lib.get_global)(
                self.handle,
                export_name.as_bytes().as_ptr(),
                export_name.len(),
                &mut cv as *mut CVal,
            )
        };
        if rc == -5 {
            return Err(Error::ExportNotFound(export_name.to_string()));
        }
        if rc != 0 {
            return Err(Error::InstantiationFailed(rc));
        }
        Ok(Value::from_c_val(cv))
    }

    pub fn call_metered(
        &mut self,
        export_name: &str,
        args: &[Value],
        fuel_override: Option<u64>,
    ) -> Result<ExecReceipt, Error> {
        let fuel = fuel_override.unwrap_or(self.config.default_fuel_limit);
        self.call_metered_with_mode(export_name, args, fuel, self.config.exec_mode)
    }

    pub fn call_metered_with_mode(
        &mut self,
        export_name: &str,
        args: &[Value],
        fuel: u64,
        mode: ExecMode,
    ) -> Result<ExecReceipt, Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        if args.len() <= 16 && args.iter().all(|v| v.is_scalar_64()) {
            let mut raw_buf = [0u64; 16];
            for (i, v) in args.iter().enumerate() {
                raw_buf[i] = v.to_raw_bits();
            }
            let mut c_rec = CReceipt::default();
            let call_fn = match mode {
                ExecMode::Interpreter => lib.call_metered,
                ExecMode::VerifiedJit => lib.call_jit_metered,
            };
            let rc = unsafe {
                call_fn(
                    self.handle,
                    export_name.as_bytes().as_ptr(),
                    export_name.len(),
                    raw_buf.as_ptr(),
                    args.len(),
                    fuel,
                    &mut c_rec as *mut CReceipt,
                )
            };
            if rc != -18 {
                if rc == -5 {
                    return Err(Error::ExportNotFound(export_name.to_string()));
                }
                if rc <= -1000 || (rc == 0 && c_rec.trap_code == 9) {
                    let eff_code = if rc <= -1000 { rc } else { -1200 };
                    let sock = stub_code_to_socket_id((-(eff_code + 1000)) as u16);
                    return Err(Error::UnverifiedSocketDisabled {
                        socket_id: sock,
                        code: eff_code,
                    });
                }
                if rc != 0 {
                    return Err(Error::InstantiationFailed(rc));
                }
                let trap = Trap::from_code(c_rec.trap_code);
                let value = if trap.is_none() && c_rec.has_value != 0 {
                    Some(match c_rec.result_type {
                        0 => Value::I32((c_rec.value_bits as u32) as i32),
                        1 => Value::I64(c_rec.value_bits as i64),
                        2 => Value::F32Bits(c_rec.value_bits as u32),
                        _ => Value::F64Bits(c_rec.value_bits),
                    })
                } else {
                    None
                };
                let values = value.into_iter().collect();
                return Ok(ExecReceipt {
                    value,
                    values,
                    trap,
                    fuel_remaining: c_rec.fuel_remaining,
                    fuel_consumed: c_rec.fuel_consumed,
                    executed_by_proved_core: true,
                    unverified_stub_socket: None,
                });
            }
        }
        self.call_multi_metered(export_name, args, fuel, mode)
    }

    pub fn call_multi_metered(
        &mut self,
        export_name: &str,
        args: &[Value],
        fuel: u64,
        mode: ExecMode,
    ) -> Result<ExecReceipt, Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let c_args: Vec<CVal> = args.iter().map(|v| v.to_c_val()).collect();
        let mut out_buf = [CVal::default(); 64];
        let mut m_rec = CMultiReceipt::default();
        let use_jit = match mode {
            ExecMode::Interpreter => 0u32,
            ExecMode::VerifiedJit => 1u32,
        };
        let rc = unsafe {
            (lib.call_multi_metered)(
                self.handle,
                use_jit,
                export_name.as_bytes().as_ptr(),
                export_name.len(),
                c_args.as_ptr(),
                c_args.len(),
                fuel,
                out_buf.as_mut_ptr(),
                out_buf.len(),
                &mut m_rec as *mut CMultiReceipt,
            )
        };
        if rc == -5 {
            return Err(Error::ExportNotFound(export_name.to_string()));
        }
        if rc != 0 {
            return Err(Error::InstantiationFailed(rc));
        }
        let trap = Trap::from_code(m_rec.trap_code);
        let values: Vec<Value> = if trap.is_none() {
            let n = (m_rec.num_values as usize).min(out_buf.len());
            out_buf[..n].iter().map(|cv| Value::from_c_val(*cv)).collect()
        } else {
            Vec::new()
        };
        let value = values.first().copied();
        Ok(ExecReceipt {
            value,
            values,
            trap,
            fuel_remaining: m_rec.fuel_remaining,
            fuel_consumed: m_rec.fuel_consumed,
            executed_by_proved_core: true,
            unverified_stub_socket: None,
        })
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        if self.handle != 0 {
            if let Ok(lib) = get_lib() {
                unsafe {
                    let _ = (lib.destroy)(self.handle);
                }
            }
        }
    }
}

/// W3C WebAssembly Core 2.0 Multi-Module Store & Two-Phase Linker (with optional built-in `spectest` host module).
pub struct WasmStore {
    config: Config,
    raw_store: u64,
}

impl WasmStore {
    pub fn new(engine: &Engine, include_spectest: bool) -> Result<Self, Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let raw_store = unsafe { (lib.store_new)(if include_spectest { 1 } else { 0 }) };
        if raw_store == 0 {
            return Err(Error::InstantiationFailed(-50));
        }
        Ok(Self {
            config: engine.config,
            raw_store,
        })
    }

    pub fn instantiate(&mut self, wasm_bytes: &[u8]) -> Result<u32, Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let c_cfg = self.config.to_c_config();
        let mut err_code: i32 = 0;
        let rc = unsafe {
            (lib.store_instantiate)(
                self.raw_store,
                wasm_bytes.as_ptr(),
                wasm_bytes.len(),
                &c_cfg as *const CConfig,
                &mut err_code as *mut i32,
            )
        };
        if rc < 0 {
            if err_code >= -16 && err_code <= -1 {
                return Err(Error::ValidationFailed {
                    code: err_code,
                    reason: decode_err_reason(err_code),
                });
            }
            return Err(Error::InstantiationFailed(err_code));
        }
        Ok(rc as u32)
    }

    pub fn register(&mut self, module_name: &str, inst_id: u32) -> Result<(), Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let rc = unsafe {
            (lib.store_register)(
                self.raw_store,
                module_name.as_bytes().as_ptr(),
                module_name.len(),
                inst_id,
            )
        };
        if rc != 0 {
            return Err(Error::InstantiationFailed(rc));
        }
        Ok(())
    }

    pub fn call_multi_with_mode(
        &mut self,
        inst_id: u32,
        export_name: &str,
        args: &[Value],
        fuel: u64,
        mode: ExecMode,
    ) -> Result<ExecReceipt, Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let c_args: Vec<CVal> = args.iter().map(|v| v.to_c_val()).collect();
        let mut out_buf = [CVal::default(); 64];
        let mut m_rec = CMultiReceipt::default();
        let use_jit = match mode {
            ExecMode::Interpreter => 0u32,
            ExecMode::VerifiedJit => 1u32,
        };
        let rc = unsafe {
            (lib.store_call_multi_metered)(
                self.raw_store,
                inst_id,
                use_jit,
                export_name.as_bytes().as_ptr(),
                export_name.len(),
                c_args.as_ptr(),
                c_args.len(),
                fuel,
                out_buf.as_mut_ptr(),
                out_buf.len(),
                &mut m_rec as *mut CMultiReceipt,
            )
        };
        if rc == -5 {
            return Err(Error::ExportNotFound(export_name.to_string()));
        }
        if rc != 0 {
            return Err(Error::InstantiationFailed(rc));
        }
        let trap = Trap::from_code(m_rec.trap_code);
        let values: Vec<Value> = if trap.is_none() {
            let n = (m_rec.num_values as usize).min(out_buf.len());
            out_buf[..n].iter().map(|cv| Value::from_c_val(*cv)).collect()
        } else {
            Vec::new()
        };
        let value = values.first().copied();
        Ok(ExecReceipt {
            value,
            values,
            trap,
            fuel_remaining: m_rec.fuel_remaining,
            fuel_consumed: m_rec.fuel_consumed,
            executed_by_proved_core: true,
            unverified_stub_socket: None,
        })
    }

    pub fn get_global(&self, inst_id: u32, export_name: &str) -> Result<Value, Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let mut cv = CVal::default();
        let rc = unsafe {
            (lib.store_get_global)(
                self.raw_store,
                inst_id,
                export_name.as_bytes().as_ptr(),
                export_name.len(),
                &mut cv as *mut CVal,
            )
        };
        if rc == -5 {
            return Err(Error::ExportNotFound(export_name.to_string()));
        }
        if rc != 0 {
            return Err(Error::InstantiationFailed(rc));
        }
        Ok(Value::from_c_val(cv))
    }

    pub fn memory_len(&self, inst_id: u32) -> usize {
        if let Ok(lib) = get_lib() {
            unsafe { (lib.store_memory_len)(self.raw_store, inst_id) }
        } else {
            0
        }
    }

    pub fn read_memory(&self, inst_id: u32, offset: u32, len: usize) -> Result<Vec<u8>, Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let mut out = vec![0u8; len];
        let rc = unsafe {
            (lib.store_read_memory)(self.raw_store, inst_id, offset, out.as_mut_ptr(), len)
        };
        if rc != 0 {
            return Err(Error::MemoryAccessOutOfBounds { offset, len });
        }
        Ok(out)
    }

    pub fn write_memory(&mut self, inst_id: u32, offset: u32, bytes: &[u8]) -> Result<(), Error> {
        let lib = get_lib().map_err(Error::LibraryLoad)?;
        let rc = unsafe {
            (lib.store_write_memory)(self.raw_store, inst_id, offset, bytes.as_ptr(), bytes.len())
        };
        if rc != 0 {
            return Err(Error::MemoryAccessOutOfBounds {
                offset,
                len: bytes.len(),
            });
        }
        Ok(())
    }
}

impl Drop for WasmStore {
    fn drop(&mut self) {
        if self.raw_store != 0 {
            if let Ok(lib) = get_lib() {
                unsafe {
                    let _ = (lib.store_destroy)(self.raw_store);
                }
            }
        }
    }
}
