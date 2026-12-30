//! Verified precompiled `PocketPy` bytecode execution for embedded stdlib
//! modules and v2 bundled applications.
//!
//! Every bytecode blob is tied to [`RUNTIME_BYTECODE_FINGERPRINT`], the 32-byte
//! SHA-256 of the exact vendored `PocketPy` sources and target ABI used to build
//! this runtime binary. Bytecode whose fingerprint does not match is rejected
//! before deserialization.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::ptr;
use std::slice;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use kipferl_format::V2Module;
use kipferl_pocketpy_sys as ffi;

include!(concat!(env!("OUT_DIR"), "/precompiled_bytecode.rs"));

type PrecompiledExecFn = Option<
    unsafe extern "C" fn(
        *const c_char,
        *const c_char,
        ffi::py_CompileMode,
        ffi::py_Ref,
        *mut bool,
    ) -> bool,
>;

unsafe extern "C" {
    fn py_set_precompiled_exec(callback: PrecompiledExecFn);
    fn py_compile_to_bytecode(
        source: *const c_char,
        filename: *const c_char,
        mode: ffi::py_CompileMode,
        out_data: *mut *mut c_void,
        out_size: *mut c_int,
    ) -> bool;
    fn py_free_bytecode(data: *mut c_void);
    fn py_execo_trusted_lz4(
        comp_data: *const c_void,
        comp_size: c_int,
        raw_size: c_int,
        filename: *const c_char,
        module: ffi::py_Ref,
    ) -> bool;
    fn py_execo_with_source(
        data: *const c_void,
        size: c_int,
        filename: *const c_char,
        source: *const c_char,
        module: ffi::py_Ref,
    ) -> bool;
}

/// Metadata and optional precompiled bytecode for a bundled v2 module.
struct BundledModuleInfo {
    lookup_key: String,
    source_len: usize,
    hash_lo: u64,
    hash_hi: u64,
    file_path: CString,
    display_filename: CString,
    package_dir: Option<CString>,
    bytecode: Option<Vec<u8>>,
}

struct PassthroughGuard;

impl Drop for PassthroughGuard {
    fn drop(&mut self) {
        ACTIVE_PASSTHROUGH_SOURCE.store(0, Ordering::Relaxed);
    }
}

static HAS_BUNDLED_MODULES: AtomicBool = AtomicBool::new(false);
static BUNDLED_MODULES_META: Mutex<Option<Vec<Arc<BundledModuleInfo>>>> = Mutex::new(None);
static ACTIVE_PASSTHROUGH_SOURCE: AtomicUsize = AtomicUsize::new(0);
static PRECOMPILED_HITS: AtomicUsize = AtomicUsize::new(0);

/// Error returned when precompiled bytecode cannot be accepted by this runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BytecodeError {
    FingerprintMismatch,
    TooLarge,
}

impl std::fmt::Display for BytecodeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FingerprintMismatch => formatter
                .write_str("precompiled bytecode does not match this kipferl runtime build"),
            Self::TooLarge => formatter.write_str("precompiled bytecode exceeds c_int length"),
        }
    }
}

impl std::error::Error for BytecodeError {}

/// Install the process-wide precompiled bytecode lookup hook in `PocketPy`.
///
/// Call this before `py_initialize()` so even `kPythonLibs_builtins` inside
/// `VM__ctor` runs from build-time precompiled bytecode.
pub fn install_hook() {
    // Keep the `.rodata` fingerprint marker reachable so release LTO/strip
    // preserves `KPFRLBC1<sha256><crc32>` for `kipferl build`.
    let _ = std::hint::black_box(&BYTECODE_FINGERPRINT_RECORD);
    // SAFETY: `precompiled_exec_callback` matches `py_PrecompiledExecFn` and
    // stays valid for the lifetime of the process.
    unsafe {
        py_set_precompiled_exec(Some(precompiled_exec_callback));
    }
}

/// Number of `py_exec` calls satisfied by precompiled bytecode in this process.
#[must_use]
pub fn hit_count() -> usize {
    PRECOMPILED_HITS.load(Ordering::Relaxed)
}

/// Execute a build-time precompiled stdlib asset directly from `.rodata`
/// without embedding or hashing its raw Python source.
///
/// Returns `None` if `asset_key` is not in the precompiled asset table.
///
/// # Safety
/// `module` must be a valid live module reference in the currently active
/// `PocketPy` VM.
pub(crate) unsafe fn exec_precompiled_asset(
    asset_key: &str,
    filename: &CStr,
    module: ffi::py_Ref,
) -> Option<bool> {
    let index = PRECOMPILED_ASSETS
        .binary_search_by_key(&asset_key, |entry| entry.key)
        .ok()?;
    let entry = PRECOMPILED_ASSETS.get(index)?;
    let end = entry.blob_offset.checked_add(entry.blob_len)?;
    let bytecode = PRECOMPILED_BLOB.get(entry.blob_offset..end)?;
    let comp_len = c_int::try_from(bytecode.len()).ok()?;
    let raw_len = c_int::try_from(entry.raw_len).ok()?;
    PRECOMPILED_HITS.fetch_add(1, Ordering::Relaxed);
    // SAFETY: `bytecode` lives in static `.rodata` for the entire process
    // lifetime, `raw_len` is its build-time uncompressed size, and `filename`
    // and `module` satisfy `py_execo_trusted_lz4`.
    Some(unsafe {
        py_execo_trusted_lz4(
            bytecode.as_ptr().cast(),
            comp_len,
            raw_len,
            filename.as_ptr(),
            module,
        )
    })
}

fn module_lookup_key(module: &V2Module) -> String {
    let slashed = module.name.replace('.', "/");
    if module.is_package {
        format!("{slashed}/__init__.py")
    } else {
        format!("{slashed}.py")
    }
}

/// Register the filename and package metadata of bundled v2 modules, so
/// `__file__` and `__path__` are below `root` and tracebacks keep the stored
/// filename, whether or not the application carries extracted assets.
pub(crate) fn set_bundled_modules(modules: &[V2Module], root: Option<&str>) {
    if modules.is_empty() {
        clear_bundled_modules();
        return;
    }
    let mut entries = Vec::with_capacity(modules.len());
    for module in modules {
        let lookup_key = module_lookup_key(module);
        let file_path_str = root.map_or_else(
            || module.filename.clone(),
            |root| format!("{root}/{}", module.filename),
        );
        let Ok(file_path) = CString::new(file_path_str.as_str()) else {
            continue;
        };
        let Ok(display_filename) = CString::new(module.filename.as_str()) else {
            continue;
        };
        let package_dir = if module.is_package {
            Path::new(&file_path_str)
                .parent()
                .and_then(|parent| parent.to_str())
                .filter(|parent| !parent.is_empty())
                .and_then(|parent| CString::new(parent).ok())
        } else {
            None
        };
        let bytes = module.source.as_bytes();
        let (hash_lo, hash_hi) = hash_source_128(bytes);
        entries.push(Arc::new(BundledModuleInfo {
            lookup_key,
            source_len: bytes.len(),
            hash_lo,
            hash_hi,
            file_path,
            display_filename,
            package_dir,
            bytecode: None,
        }));
    }
    if let Ok(mut guard) = BUNDLED_MODULES_META.lock() {
        *guard = Some(entries);
        HAS_BUNDLED_MODULES.store(true, Ordering::Release);
    }
}

/// Clear bundled v2 module metadata after exit callbacks have completed.
pub(crate) fn clear_bundled_modules() {
    HAS_BUNDLED_MODULES.store(false, Ordering::Release);
    if let Ok(mut guard) = BUNDLED_MODULES_META.lock() {
        *guard = None;
    }
}

/// Attach verified precompiled bytecode to already-registered bundled v2 modules.
///
/// # Errors
/// Returns [`BytecodeError::FingerprintMismatch`] when `fingerprint` does not
/// match [`RUNTIME_BYTECODE_FINGERPRINT`].
pub(crate) fn attach_bundled_module_bytecode(
    fingerprint: &[u8; 32],
    modules: &[V2Module],
    module_bytecodes: &[Vec<u8>],
) -> Result<(), BytecodeError> {
    verify_fingerprint(fingerprint)?;
    if let Ok(mut guard) = BUNDLED_MODULES_META.lock()
        && let Some(existing) = guard.as_mut()
    {
        for (module, bytecode) in modules.iter().zip(module_bytecodes.iter()) {
            if bytecode.is_empty() {
                continue;
            }
            let key = module_lookup_key(module);
            let bytes = module.source.as_bytes();
            let (hash_lo, hash_hi) = hash_source_128(bytes);
            if let Some(slot) = existing.iter_mut().find(|entry| {
                entry.lookup_key == key
                    && entry.source_len == bytes.len()
                    && entry.hash_lo == hash_lo
                    && entry.hash_hi == hash_hi
            }) {
                *slot = Arc::new(BundledModuleInfo {
                    lookup_key: slot.lookup_key.clone(),
                    source_len: slot.source_len,
                    hash_lo: slot.hash_lo,
                    hash_hi: slot.hash_hi,
                    file_path: slot.file_path.clone(),
                    display_filename: slot.display_filename.clone(),
                    package_dir: slot.package_dir.clone(),
                    bytecode: Some(bytecode.clone()),
                });
            }
        }
    }
    Ok(())
}

/// Register bundled v2 module bytecode after verifying its runtime fingerprint.
///
/// # Errors
/// Returns [`BytecodeError::FingerprintMismatch`] when `fingerprint` does not
/// match [`RUNTIME_BYTECODE_FINGERPRINT`].
pub fn set_bundled_module_bytecode(
    fingerprint: &[u8; 32],
    modules: &[(String, Vec<u8>)],
) -> Result<(), BytecodeError> {
    verify_fingerprint(fingerprint)?;
    if let Ok(mut guard) = BUNDLED_MODULES_META.lock()
        && let Some(existing) = guard.as_mut()
    {
        for (source, bytecode) in modules {
            if bytecode.is_empty() {
                continue;
            }
            let bytes = source.as_bytes();
            let (hash_lo, hash_hi) = hash_source_128(bytes);
            for slot in existing.iter_mut() {
                if slot.source_len == bytes.len()
                    && slot.hash_lo == hash_lo
                    && slot.hash_hi == hash_hi
                {
                    *slot = Arc::new(BundledModuleInfo {
                        lookup_key: slot.lookup_key.clone(),
                        source_len: slot.source_len,
                        hash_lo: slot.hash_lo,
                        hash_hi: slot.hash_hi,
                        file_path: slot.file_path.clone(),
                        display_filename: slot.display_filename.clone(),
                        package_dir: slot.package_dir.clone(),
                        bytecode: Some(bytecode.clone()),
                    });
                }
            }
        }
    }
    Ok(())
}

/// Verify `fingerprint` against [`RUNTIME_BYTECODE_FINGERPRINT`].
///
/// # Errors
/// Returns [`BytecodeError::FingerprintMismatch`] if the fingerprints differ.
pub fn verify_fingerprint(fingerprint: &[u8; 32]) -> Result<(), BytecodeError> {
    if fingerprint == &RUNTIME_BYTECODE_FINGERPRINT {
        Ok(())
    } else {
        Err(BytecodeError::FingerprintMismatch)
    }
}

/// Execute serialized `CodeObject` bytecode after verifying its fingerprint.
///
/// Passing `Some(source)` attaches the source text to `SourceData` so tracebacks
/// include exact source lines alongside filenames and line numbers.
///
/// # Safety
/// `module` must be either null (`__main__`) or a valid live module reference in
/// the currently active `PocketPy` VM.
///
/// # Errors
/// Returns [`BytecodeError`] if the fingerprint does not match or the buffer
/// size exceeds `c_int`.
pub(crate) unsafe fn execute_verified_bytecode(
    fingerprint: &[u8; 32],
    bytecode: &[u8],
    filename: &CStr,
    source: Option<&CStr>,
    module: ffi::py_Ref,
) -> Result<bool, BytecodeError> {
    verify_fingerprint(fingerprint)?;
    let size = c_int::try_from(bytecode.len()).map_err(|_| BytecodeError::TooLarge)?;
    let source_ptr = source.map_or(ptr::null(), CStr::as_ptr);
    PRECOMPILED_HITS.fetch_add(1, Ordering::Relaxed);
    // SAFETY: `bytecode` is readable for `size` bytes, `filename` and optional
    // `source` are NUL-terminated for the duration of the call, and the caller
    // guarantees `module` is null or a live module object in the active VM.
    Ok(unsafe {
        py_execo_with_source(
            bytecode.as_ptr().cast(),
            size,
            filename.as_ptr(),
            source_ptr,
            module,
        )
    })
}

/// Compile `source` into serialized `PocketPy` `CodeObject` bytes for this exact
/// runtime build, returning `None` if `PocketPy` raises a compilation error.
#[must_use]
pub(crate) fn compile_to_bytecode(source: &CStr, filename: &CStr) -> Option<Vec<u8>> {
    let mut data: *mut c_void = ptr::null_mut();
    let mut size: c_int = 0;
    // SAFETY: `source` and `filename` are valid NUL-terminated strings and
    // `out_data`/`out_size` are writable stack locals.
    let ok = unsafe {
        py_compile_to_bytecode(
            source.as_ptr(),
            filename.as_ptr(),
            ffi::py_CompileMode_EXEC_MODE,
            &raw mut data,
            &raw mut size,
        )
    };
    if !ok || data.is_null() {
        return None;
    }
    let Ok(len) = usize::try_from(size) else {
        // SAFETY: `data` was allocated by `py_compile_to_bytecode`.
        unsafe { py_free_bytecode(data) };
        return None;
    };
    // SAFETY: `py_compile_to_bytecode` returned `len` initialized bytes owned
    // until `py_free_bytecode`.
    let bytes = unsafe { slice::from_raw_parts(data.cast::<u8>(), len) }.to_vec();
    // SAFETY: release PocketPy's serialized bytecode buffer via its matching free.
    unsafe { py_free_bytecode(data) };
    Some(bytes)
}

unsafe fn set_module_file_and_path(
    module: ffi::py_Ref,
    file_path: &CStr,
    package_dir: Option<&CStr>,
) {
    let bytes = file_path.to_bytes();
    if let Ok(length) = c_int::try_from(bytes.len()) {
        // SAFETY: `module` is a live module in the active VM; `tmp` stays
        // rooted on the operand stack until popped after `py_setdict`.
        unsafe {
            let tmp = ffi::py_pushtmp();
            let dst = ffi::py_newstrn(tmp, length);
            ptr::copy_nonoverlapping(bytes.as_ptr(), dst.cast::<u8>(), bytes.len());
            ffi::py_setdict(module, ffi::py_name(c"__file__".as_ptr()), tmp);
            ffi::py_pop();
        }
    }
    if let Some(dir) = package_dir {
        let dir_bytes = dir.to_bytes();
        if let Ok(length) = c_int::try_from(dir_bytes.len()) {
            // SAFETY: both `list_slot` and `str_slot` are rooted on the VM
            // operand stack while constructing `[package_dir]`.
            unsafe {
                let list_slot = ffi::py_pushtmp();
                ffi::py_newlist(list_slot);
                let str_slot = ffi::py_pushtmp();
                let dst = ffi::py_newstrn(str_slot, length);
                ptr::copy_nonoverlapping(dir_bytes.as_ptr(), dst.cast::<u8>(), dir_bytes.len());
                ffi::py_list_append(list_slot, str_slot);
                ffi::py_setdict(module, ffi::py_name(c"__path__".as_ptr()), list_slot);
                ffi::py_pop();
                ffi::py_pop();
            }
        }
    }
}

unsafe fn try_exec_bundled_module(
    source_ptr: *const c_char,
    filename_ptr: *const c_char,
    source_bytes: &[u8],
    module: ffi::py_Ref,
    out_ok: *mut bool,
) -> bool {
    if module.is_null() || !HAS_BUNDLED_MODULES.load(Ordering::Acquire) {
        return false;
    }
    let source_len = source_bytes.len();
    // SAFETY: `filename_ptr` is non-null and NUL-terminated per `py_exec`.
    let filename_bytes = unsafe { CStr::from_ptr(filename_ptr) }.to_bytes();
    let (hash_lo, hash_hi) = hash_source_128(source_bytes);
    let matched = BUNDLED_MODULES_META.lock().ok().and_then(|guard| {
        guard.as_ref().and_then(|entries| {
            entries
                .iter()
                .find(|entry| {
                    entry.lookup_key.as_bytes() == filename_bytes
                        && entry.source_len == source_len
                        && entry.hash_lo == hash_lo
                        && entry.hash_hi == hash_hi
                })
                .cloned()
        })
    });
    let Some(entry) = matched else {
        return false;
    };
    // SAFETY: `module` is a live module object passed by `py_import`.
    unsafe {
        set_module_file_and_path(module, &entry.file_path, entry.package_dir.as_deref());
    }
    let ok = if let Some(bytecode) = &entry.bytecode
        && let Ok(bc_len) = c_int::try_from(bytecode.len())
    {
        PRECOMPILED_HITS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: `entry` owns `bytecode` and `display_filename` for the
        // duration of the call; `source_ptr` and `module` come from `py_exec`.
        unsafe {
            py_execo_with_source(
                bytecode.as_ptr().cast(),
                bc_len,
                entry.display_filename.as_ptr(),
                source_ptr,
                module,
            )
        }
    } else {
        ACTIVE_PASSTHROUGH_SOURCE.store(source_ptr.addr(), Ordering::Relaxed);
        let _guard = PassthroughGuard;
        // SAFETY: `source_ptr` and `module` come directly from `py_exec`,
        // `display_filename` is NUL-terminated for the call, and
        // `ACTIVE_PASSTHROUGH_SOURCE` lets the immediate re-entry fall through
        // to PocketPy's compiler with the stored filename.
        unsafe {
            ffi::py_exec(
                source_ptr,
                entry.display_filename.as_ptr(),
                ffi::py_CompileMode_EXEC_MODE,
                module,
            )
        }
    };
    // SAFETY: `out_ok` is non-null and writable per `py_exec` contract.
    unsafe { *out_ok = ok };
    true
}

unsafe extern "C" fn precompiled_exec_callback(
    source_ptr: *const c_char,
    filename_ptr: *const c_char,
    mode: ffi::py_CompileMode,
    module: ffi::py_Ref,
    out_ok: *mut bool,
) -> bool {
    if mode != ffi::py_CompileMode_EXEC_MODE
        || source_ptr.is_null()
        || filename_ptr.is_null()
        || out_ok.is_null()
    {
        return false;
    }
    let passthrough = ACTIVE_PASSTHROUGH_SOURCE.load(Ordering::Relaxed);
    if passthrough != 0 && passthrough == source_ptr.addr() {
        ACTIVE_PASSTHROUGH_SOURCE.store(0, Ordering::Relaxed);
        return false;
    }

    // SAFETY: `py_exec` passes valid NUL-terminated `source` and `filename`.
    let source_bytes = unsafe { CStr::from_ptr(source_ptr) }.to_bytes();
    let source_len = source_bytes.len();

    // 1. Check bundled v2 module metadata (and optional bytecode) first so
    //    `__file__`, `__path__`, and traceback filenames always reflect the
    //    stored module path, even for tiny/empty modules or apps with assets.
    // SAFETY: pointers and `out_ok` were validated above.
    if unsafe { try_exec_bundled_module(source_ptr, filename_ptr, source_bytes, module, out_ok) } {
        return true;
    }

    // 2. Check build-time precompiled stdlib modules (zero-copy directly from `.rodata`).
    let start = PRECOMPILED_ENTRIES.partition_point(|entry| entry.source_len < source_len);
    if let Some(tail) = PRECOMPILED_ENTRIES.get(start..)
        && tail.first().is_some_and(|e| e.source_len == source_len)
    {
        let (hash_lo, hash_hi) = hash_source_128(source_bytes);
        for entry in tail {
            if entry.source_len != source_len {
                break;
            }
            if entry.hash_lo == hash_lo && entry.hash_hi == hash_hi {
                let Some(end) = entry.blob_offset.checked_add(entry.blob_len) else {
                    return false;
                };
                let Some(bytecode) = PRECOMPILED_BLOB.get(entry.blob_offset..end) else {
                    return false;
                };
                let Ok(comp_len) = c_int::try_from(bytecode.len()) else {
                    return false;
                };
                let Ok(raw_len) = c_int::try_from(entry.raw_len) else {
                    return false;
                };
                PRECOMPILED_HITS.fetch_add(1, Ordering::Relaxed);
                // SAFETY: `bytecode` lives in static `.rodata` for the entire
                // process lifetime, `raw_len` is its build-time uncompressed size,
                // and `filename_ptr`/`module` come directly from `py_exec`.
                let ok = unsafe {
                    py_execo_trusted_lz4(
                        bytecode.as_ptr().cast(),
                        comp_len,
                        raw_len,
                        filename_ptr,
                        module,
                    )
                };
                // SAFETY: `out_ok` is non-null and writable per `py_exec` contract.
                unsafe { *out_ok = ok };
                return true;
            }
        }
    }

    false
}

fn hash_source_128(data: &[u8]) -> (u64, u64) {
    let mut h1 = 0xcbf2_9ce4_8422_2325_u64 ^ u64::try_from(data.len()).unwrap_or(0);
    let mut h2 = 0x9e37_79b9_7f4a_7c15_u64 ^ u64::try_from(data.len()).unwrap_or(0);
    let mut chunks = data.chunks_exact(8);
    for chunk in &mut chunks {
        if let Ok(bytes) = <[u8; 8]>::try_from(chunk) {
            let word = u64::from_le_bytes(bytes);
            h1 = (h1 ^ word).wrapping_mul(0x0000_0100_0000_01b3);
            h2 = h2
                .rotate_left(27)
                .wrapping_add(word)
                .wrapping_mul(0xbf58_476d_1ce4_e5b9);
        }
    }
    let rem = chunks.remainder();
    if !rem.is_empty() {
        let mut tail = [0_u8; 8];
        if let Some(dst) = tail.get_mut(..rem.len()) {
            dst.copy_from_slice(rem);
        }
        let word = u64::from_le_bytes(tail);
        h1 = (h1 ^ word).wrapping_mul(0x0000_0100_0000_01b3);
        h2 = h2
            .rotate_left(27)
            .wrapping_add(word)
            .wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }
    h1 ^= h1 >> 33;
    h2 ^= h2 >> 31;
    (h1, h2)
}

#[cfg(test)]
mod tests {
    use super::{
        BytecodeError, PRECOMPILED_ASSETS, PRECOMPILED_BLOB, PRECOMPILED_ENTRIES,
        RUNTIME_BYTECODE_FINGERPRINT, hash_source_128, verify_fingerprint,
    };

    #[test]
    fn fingerprint_verification_rejects_mismatched_builds() {
        assert!(verify_fingerprint(&RUNTIME_BYTECODE_FINGERPRINT).is_ok());
        let mut wrong = RUNTIME_BYTECODE_FINGERPRINT;
        wrong[0] ^= 0xff;
        assert_eq!(
            verify_fingerprint(&wrong),
            Err(BytecodeError::FingerprintMismatch)
        );
    }

    #[test]
    fn build_precompiled_embedded_modules_and_hashes_distinguish_sources() {
        assert!(
            PRECOMPILED_ENTRIES.len() >= 15,
            "expected build.rs to precompile stdlib modules, got {}",
            PRECOMPILED_ENTRIES.len()
        );
        let mut total_compressed = 0_usize;
        let mut total_raw = 0_usize;
        for entry in PRECOMPILED_ENTRIES {
            assert!(entry.raw_len > 0);
            assert!(entry.blob_len > 0);
            total_compressed = total_compressed.saturating_add(entry.blob_len);
            total_raw = total_raw.saturating_add(entry.raw_len);
        }
        assert!(
            total_compressed < total_raw,
            "expected LZ4-compressed bytecode ({total_compressed} B) to shrink raw bytecode ({total_raw} B)"
        );
        assert_ne!(
            hash_source_128(b"print(1)\n"),
            hash_source_128(b"print(2)\n")
        );
        assert!(
            PRECOMPILED_ASSETS.len() >= 30,
            "expected precompiled asset table to cover embedded stdlib files, got {}",
            PRECOMPILED_ASSETS.len()
        );
        for window in PRECOMPILED_ASSETS.windows(2) {
            if let [left, right] = window {
                assert!(
                    left.key < right.key,
                    "PRECOMPILED_ASSETS must stay strictly sorted: {:?} >= {:?}",
                    left.key,
                    right.key
                );
            }
        }
        for asset in PRECOMPILED_ASSETS {
            let end = asset
                .blob_offset
                .checked_add(asset.blob_len)
                .expect("asset slice end");
            assert!(
                end <= PRECOMPILED_BLOB.len(),
                "asset {} out of bounds",
                asset.key
            );
            assert!(asset.raw_len > 0, "asset {} raw_len must be > 0", asset.key);
        }
    }
}
