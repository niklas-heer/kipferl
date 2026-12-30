//! Kipferl v2 self-executing payload container and ELF trailer wire format.

use alloc::string::String;
use alloc::vec::Vec;
use core::error::Error;
use core::fmt;

/// Magic marker framing the 32-byte v2 ELF trailer.
pub const V2_TRAILER_MAGIC: [u8; 8] = *b"KPFRL002";
/// Encoded size of a [`V2Trailer`] in bytes.
pub const V2_TRAILER_SIZE: usize = 32;
const V2_TRAILER_SIZE_U64: u64 = 32;

/// Magic header at the start of an encoded [`V2Payload`].
pub const V2_PAYLOAD_MAGIC: [u8; 8] = *b"KPFRLP02";
/// Current v2 payload format version.
pub const V2_PAYLOAD_VERSION: u32 = 2;
/// Fixed byte size of the [`V2Payload`] header.
pub const V2_PAYLOAD_HEADER_SIZE: usize = 40;

/// Mach-O segment name holding the embedded v2 payload.
pub const V2_MACHO_SEGMENT: &str = "__KIPFERL";
/// Mach-O section name inside [`V2_MACHO_SEGMENT`].
pub const V2_MACHO_SECTION: &str = "__payload";
/// Placeholder bytes placed in the bare macOS runtime's `__KIPFERL,__payload` section.
pub const V2_MACHO_PLACEHOLDER: [u8; 8] = *b"KPFRLV2\0";

/// 8-byte prefix placed immediately before a runtime binary's 32-byte SHA-256
/// bytecode compatibility fingerprint and 4-byte IEEE CRC-32 check.
pub const BYTECODE_FINGERPRINT_MAGIC: [u8; 8] = *b"KPFRLBC1";
/// Byte size of the runtime bytecode fingerprint record (`magic + sha256 + crc32`).
pub const BYTECODE_FINGERPRINT_RECORD_SIZE: usize = 44;

/// 16-byte prefix immediately preceding the 1-byte sealed-app mode flag in
/// `pocketpy-kipferl`'s loaded `.data` segment.
pub const V2_APP_MARKER_PREFIX: [u8; 16] = *b"KPFRLAPPMODE001:";
/// 7-byte suffix immediately following the 1-byte sealed-app mode flag.
pub const V2_APP_MARKER_SUFFIX: [u8; 7] = *b":END001";
/// Byte length of the sealed-app marker record (`prefix + mode + suffix`).
pub const V2_APP_MARKER_SIZE: usize = 24;
/// Mode byte in an unbuilt runtime binary (acts as an interpreter when no payload is present).
pub const V2_APP_MODE_INTERPRETER: u8 = 0;
/// Mode byte patched by `kipferl build` into a standalone application binary.
pub const V2_APP_MODE_SEALED: u8 = 1;
const V2_FLAG_HAS_BYTECODE: u32 = 1 << 0;
const V2_FLAG_ASSET_MODES: u32 = 1 << 1;

const MAX_MODULES: usize = 4_096;
const MAX_ASSET_DIRS: usize = 4_096;
const MAX_ASSET_FILES: usize = 4_096;
const MAX_PAYLOAD_BYTES: usize = 256 * 1024 * 1024;
const ELF_HEADER_SIZE: usize = 64;
const ELF_PHDR_SIZE: usize = 56;
const ELF_MAGIC: [u8; 4] = *b"\x7fELF";

/// Version 2 trailer appended to self-executing ELF binaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct V2Trailer {
    pub payload_offset: u64,
    pub payload_size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum V2TrailerError {
    WrongSize { actual: usize },
    InvalidLeadingMagic,
    InvalidTrailingMagic,
    FileTooSmall,
    PayloadStartsAtZero,
    EmptyPayload,
    IntegerOverflow,
    LayoutMismatch,
}

impl fmt::Display for V2TrailerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongSize { actual } => write!(
                formatter,
                "v2 trailer must be {V2_TRAILER_SIZE} bytes, got {actual}"
            ),
            Self::InvalidLeadingMagic => formatter.write_str("invalid leading v2 trailer magic"),
            Self::InvalidTrailingMagic => formatter.write_str("invalid trailing v2 trailer magic"),
            Self::FileTooSmall => formatter.write_str("file is smaller than the v2 trailer"),
            Self::PayloadStartsAtZero => {
                formatter.write_str("v2 payload offset must follow the runtime binary")
            }
            Self::EmptyPayload => formatter.write_str("v2 payload is empty"),
            Self::IntegerOverflow => formatter.write_str("v2 payload range overflows u64"),
            Self::LayoutMismatch => {
                formatter.write_str("v2 payload does not end directly before the trailer")
            }
        }
    }
}

impl Error for V2TrailerError {}

impl V2Trailer {
    #[must_use]
    pub fn encode(self) -> [u8; V2_TRAILER_SIZE] {
        let mut bytes = [0; V2_TRAILER_SIZE];
        for (destination, field) in bytes.chunks_exact_mut(8).zip([
            V2_TRAILER_MAGIC,
            self.payload_offset.to_le_bytes(),
            self.payload_size.to_le_bytes(),
            V2_TRAILER_MAGIC,
        ]) {
            destination.copy_from_slice(&field);
        }
        bytes
    }

    /// Decode a 32-byte v2 ELF trailer without validating file bounds.
    ///
    /// # Errors
    /// Returns [`V2TrailerError`] if the slice is not 32 bytes or either magic
    /// marker does not match [`V2_TRAILER_MAGIC`].
    pub fn decode(bytes: &[u8]) -> Result<Self, V2TrailerError> {
        let bytes: &[u8; V2_TRAILER_SIZE] =
            bytes.try_into().map_err(|_| V2TrailerError::WrongSize {
                actual: bytes.len(),
            })?;
        let (fields, _) = bytes.as_chunks::<8>();
        let [leading, payload_offset, payload_size, trailing] = fields else {
            return Err(V2TrailerError::WrongSize {
                actual: bytes.len(),
            });
        };
        if leading != &V2_TRAILER_MAGIC {
            return Err(V2TrailerError::InvalidLeadingMagic);
        }
        if trailing != &V2_TRAILER_MAGIC {
            return Err(V2TrailerError::InvalidTrailingMagic);
        }
        Ok(Self {
            payload_offset: u64::from_le_bytes(*payload_offset),
            payload_size: u64::from_le_bytes(*payload_size),
        })
    }

    /// Decode a v2 trailer from the final 32 bytes of `file`.
    ///
    /// # Errors
    /// Returns [`V2TrailerError`] if `file` is shorter than 32 bytes or its
    /// final trailer has an invalid magic marker.
    pub fn decode_from_end(file: &[u8]) -> Result<Self, V2TrailerError> {
        let trailer = file
            .last_chunk::<V2_TRAILER_SIZE>()
            .ok_or(V2TrailerError::WrongSize { actual: file.len() })?;
        Self::decode(trailer)
    }

    /// Validate that the payload sits strictly after the runtime start and ends
    /// immediately before the 32-byte trailer.
    ///
    /// # Errors
    /// Returns [`V2TrailerError`] if the trailer describes a truncated, empty,
    /// overflowing, or misaligned payload range.
    pub fn validate_layout(self, file_size: u64) -> Result<(), V2TrailerError> {
        let trailer_offset = file_size
            .checked_sub(V2_TRAILER_SIZE_U64)
            .ok_or(V2TrailerError::FileTooSmall)?;
        if self.payload_offset < u64::try_from(ELF_HEADER_SIZE).unwrap_or(64) {
            return Err(V2TrailerError::PayloadStartsAtZero);
        }
        if self.payload_size == 0 {
            return Err(V2TrailerError::EmptyPayload);
        }
        let payload_end = self
            .payload_offset
            .checked_add(self.payload_size)
            .ok_or(V2TrailerError::IntegerOverflow)?;
        if payload_end != trailer_offset {
            return Err(V2TrailerError::LayoutMismatch);
        }
        Ok(())
    }
}

/// Compute the byte end of a 64-bit little-endian ELF image from its header and
/// program header table.
///
/// Used to detect truncated v2 payloads appended after an ELF binary when the
/// trailing [`V2Trailer`] was cut off.
#[must_use]
pub fn elf64_image_end(prefix: &[u8]) -> Option<u64> {
    let header = prefix.get(..ELF_HEADER_SIZE)?;
    if header.get(..4)? != ELF_MAGIC {
        return None;
    }
    // Require 64-bit (2), little-endian (1).
    if *header.get(4)? != 2 || *header.get(5)? != 1 {
        return None;
    }
    let program_header_offset = read_u64_le(header, 32)?;
    let section_header_offset = read_u64_le(header, 40)?;
    let program_entry_size = u64::from(read_u16_le(header, 54)?);
    let program_entry_count = u64::from(read_u16_le(header, 56)?);
    let section_entry_size = u64::from(read_u16_le(header, 58)?);
    let section_entry_count = u64::from(read_u16_le(header, 60)?);

    let mut image_end = if section_header_offset != 0 && section_entry_count != 0 {
        section_header_offset.checked_add(section_entry_size.checked_mul(section_entry_count)?)?
    } else {
        0
    };

    if program_header_offset != 0
        && program_entry_count != 0
        && usize::try_from(program_entry_size).ok()? >= ELF_PHDR_SIZE
    {
        for index in 0..program_entry_count {
            let offset =
                program_header_offset.checked_add(index.checked_mul(program_entry_size)?)?;
            let start = usize::try_from(offset).ok()?;
            let end = start.checked_add(ELF_PHDR_SIZE)?;
            let Some(phdr) = prefix.get(start..end) else {
                break;
            };
            let p_offset = read_u64_le(phdr, 8)?;
            let p_filesz = read_u64_le(phdr, 32)?;
            let seg_end = p_offset.checked_add(p_filesz)?;
            if seg_end > image_end {
                image_end = seg_end;
            }
        }
    }

    (image_end >= u64::try_from(ELF_HEADER_SIZE).ok()?).then_some(image_end)
}

/// A bundled Python module stored inside a [`V2Payload`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct V2Module {
    /// Dotted import name, such as `"package.helpers"`.
    pub name: String,
    /// Original relative path for `__file__` and tracebacks.
    pub filename: String,
    /// True when the module comes from `__init__.py`.
    pub is_package: bool,
    /// Raw UTF-8 Python source.
    pub source: String,
}

/// A bundled binary asset file stored inside a [`V2Payload`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct V2AssetFile {
    /// Project-relative path.
    pub path: String,
    /// Raw file contents.
    pub data: Vec<u8>,
    /// Whether the original asset file had any Unix execute bit set.
    pub executable: bool,
}

/// Error returned when locating or patching the loaded v2 app-mode marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum V2AppMarkerError {
    Ambiguous,
    InvalidMode { mode: u8 },
}

impl fmt::Display for V2AppMarkerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ambiguous => {
                formatter.write_str("runtime binary contains multiple v2 app-mode markers")
            }
            Self::InvalidMode { mode } => {
                write!(formatter, "invalid v2 app-mode marker value {mode}")
            }
        }
    }
}

impl Error for V2AppMarkerError {}

fn find_v2_app_marker_offset(binary: &[u8]) -> Result<Option<usize>, V2AppMarkerError> {
    let mut found: Option<usize> = None;
    let mut offset = 0_usize;
    while let Some(rest) = binary.get(offset..) {
        if rest.len() < V2_APP_MARKER_SIZE {
            break;
        }
        let Some(pos) = rest
            .windows(V2_APP_MARKER_PREFIX.len())
            .position(|window| window == V2_APP_MARKER_PREFIX)
        else {
            break;
        };
        let Some(rec_start) = offset.checked_add(pos) else {
            break;
        };
        let Some(mode_offset) = rec_start.checked_add(V2_APP_MARKER_PREFIX.len()) else {
            break;
        };
        let Some(suffix_start) = mode_offset.checked_add(1) else {
            break;
        };
        let Some(suffix_end) = suffix_start.checked_add(V2_APP_MARKER_SUFFIX.len()) else {
            break;
        };
        if binary.get(suffix_start..suffix_end) == Some(V2_APP_MARKER_SUFFIX.as_slice()) {
            let mode = binary.get(mode_offset).copied().unwrap_or(u8::MAX);
            if mode != V2_APP_MODE_INTERPRETER && mode != V2_APP_MODE_SEALED {
                return Err(V2AppMarkerError::InvalidMode { mode });
            }
            if found.is_some() {
                return Err(V2AppMarkerError::Ambiguous);
            }
            found = Some(mode_offset);
            offset = suffix_end;
        } else {
            let Some(next) = rec_start.checked_add(1) else {
                break;
            };
            offset = next;
        }
    }
    Ok(found)
}

/// Read the v2 app-mode marker byte from a runtime or packaged binary, if present.
///
/// # Errors
/// Returns [`V2AppMarkerError`] if multiple markers exist or the mode byte is
/// neither [`V2_APP_MODE_INTERPRETER`] nor [`V2_APP_MODE_SEALED`].
pub fn read_v2_app_marker(binary: &[u8]) -> Result<Option<u8>, V2AppMarkerError> {
    let Some(mode_offset) = find_v2_app_marker_offset(binary)? else {
        return Ok(None);
    };
    Ok(binary.get(mode_offset).copied())
}

/// Patch the unique loaded v2 app-mode marker in `binary` to [`V2_APP_MODE_SEALED`].
///
/// Returns `Ok(true)` if a marker was patched or `Ok(false)` if the binary
/// carries no marker (for example, a pre-0.10 runtime).
///
/// # Errors
/// Returns [`V2AppMarkerError`] if multiple markers exist or the mode byte is
/// invalid.
pub fn seal_v2_app_marker(binary: &mut [u8]) -> Result<bool, V2AppMarkerError> {
    let Some(mode_offset) = find_v2_app_marker_offset(binary)? else {
        return Ok(false);
    };
    binary.get_mut(mode_offset).map_or(Ok(false), |slot| {
        *slot = V2_APP_MODE_SEALED;
        Ok(true)
    })
}

/// Locate the unique 32-byte runtime bytecode fingerprint embedded inside a
/// compiled `kipferl-runtime` executable (ELF or Mach-O).
///
/// Each valid record is 44 bytes: `KPFRLBC1 || sha256(32) || crc32_ieee(40)`.
/// Spurious occurrences of the 8-byte magic (for example in constants or debug
/// strings) are ignored because their CRC-32 does not match. Returns `None` if
/// no valid record is found or if two valid records disagree.
#[must_use]
pub fn find_runtime_bytecode_fingerprint(binary: &[u8]) -> Option<[u8; 32]> {
    let mut found: Option<[u8; 32]> = None;
    let mut offset = 0_usize;
    while let Some(rest) = binary.get(offset..) {
        if rest.len() < BYTECODE_FINGERPRINT_RECORD_SIZE {
            break;
        }
        let Some(pos) = rest
            .windows(BYTECODE_FINGERPRINT_MAGIC.len())
            .position(|window| window == BYTECODE_FINGERPRINT_MAGIC)
        else {
            break;
        };
        let rec_start = offset.checked_add(pos)?;
        let rec_end = rec_start.checked_add(BYTECODE_FINGERPRINT_RECORD_SIZE)?;
        let Some(record) = binary.get(rec_start..rec_end) else {
            break;
        };
        let body = record.get(..40)?;
        let expected_crc = read_u32_le(record, 40)?;
        if crc32_ieee(body) == expected_crc {
            let fp: [u8; 32] = body.get(8..40)?.try_into().ok()?;
            if let Some(existing) = found {
                if existing != fp {
                    return None;
                }
            } else {
                found = Some(fp);
            }
            offset = rec_end;
        } else {
            offset = rec_start.checked_add(1)?;
        }
    }
    found
}

/// Optional precompiled `PocketPy` bytecode tied to a specific runtime build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct V2Bytecode {
    /// 32-byte SHA-256 fingerprint of the exact `PocketPy` runtime build.
    pub runtime_fingerprint: [u8; 32],
    /// Serialized `CodeObject` bytes for [`V2Payload::entry_source`].
    pub entry: Vec<u8>,
    /// Serialized `CodeObject` bytes parallel to [`V2Payload::modules`]; an
    /// empty entry falls back to compiling that module's source.
    pub modules: Vec<Vec<u8>>,
}

/// Complete application payload embedded inside a Kipferl v2 executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct V2Payload {
    pub entry_filename: String,
    pub entry_source: String,
    pub modules: Vec<V2Module>,
    pub asset_directories: Vec<String>,
    pub asset_files: Vec<V2AssetFile>,
    pub bytecode: Option<V2Bytecode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum V2PayloadError {
    TooShort,
    InvalidMagic,
    UnsupportedVersion { version: u32 },
    UnsupportedFlags { flags: u32 },
    ChecksumMismatch,
    Truncated,
    TrailingBytes,
    InvalidUtf8,
    LimitExceeded,
    LengthOverflow,
}

impl fmt::Display for V2PayloadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => formatter.write_str("v2 payload is shorter than its header"),
            Self::InvalidMagic => formatter.write_str("invalid v2 payload magic"),
            Self::UnsupportedVersion { version } => {
                write!(formatter, "unsupported v2 payload version {version}")
            }
            Self::UnsupportedFlags { flags } => {
                write!(formatter, "unsupported v2 payload flags {flags:#x}")
            }
            Self::ChecksumMismatch => {
                formatter.write_str("v2 payload checksum mismatch (corrupted executable)")
            }
            Self::Truncated => formatter.write_str("v2 payload is truncated"),
            Self::TrailingBytes => formatter.write_str("v2 payload has unexpected trailing bytes"),
            Self::InvalidUtf8 => formatter.write_str("v2 payload contains invalid UTF-8"),
            Self::LimitExceeded => formatter.write_str("v2 payload exceeds structural limits"),
            Self::LengthOverflow => formatter.write_str("v2 payload field length exceeds u32"),
        }
    }
}

impl Error for V2PayloadError {}

impl V2Payload {
    /// Encode this payload into a self-describing byte vector protected by CRC-32.
    ///
    /// # Errors
    /// Returns [`V2PayloadError::LimitExceeded`] or [`V2PayloadError::LengthOverflow`]
    /// if counts or byte lengths exceed format limits.
    pub fn encode(&self) -> Result<Vec<u8>, V2PayloadError> {
        if self.modules.len() > MAX_MODULES
            || self.asset_directories.len() > MAX_ASSET_DIRS
            || self.asset_files.len() > MAX_ASSET_FILES
        {
            return Err(V2PayloadError::LimitExceeded);
        }
        let mut body = Vec::new();
        body.extend_from_slice(&u32_len(self.entry_filename.len())?.to_le_bytes());
        body.extend_from_slice(&u32_len(self.entry_source.len())?.to_le_bytes());
        body.extend_from_slice(&u32_len(self.modules.len())?.to_le_bytes());
        body.extend_from_slice(&u32_len(self.asset_directories.len())?.to_le_bytes());
        body.extend_from_slice(&u32_len(self.asset_files.len())?.to_le_bytes());
        body.extend_from_slice(self.entry_filename.as_bytes());
        body.extend_from_slice(self.entry_source.as_bytes());

        for module in &self.modules {
            body.extend_from_slice(&u32_len(module.name.len())?.to_le_bytes());
            body.extend_from_slice(&u32_len(module.filename.len())?.to_le_bytes());
            body.extend_from_slice(&u32_len(module.source.len())?.to_le_bytes());
            body.push(u8::from(module.is_package));
            body.extend_from_slice(module.name.as_bytes());
            body.extend_from_slice(module.filename.as_bytes());
            body.extend_from_slice(module.source.as_bytes());
        }

        for directory in &self.asset_directories {
            body.extend_from_slice(&u32_len(directory.len())?.to_le_bytes());
            body.extend_from_slice(directory.as_bytes());
        }

        for asset in &self.asset_files {
            body.extend_from_slice(&u32_len(asset.path.len())?.to_le_bytes());
            body.extend_from_slice(&u32_len(asset.data.len())?.to_le_bytes());
            body.extend_from_slice(asset.path.as_bytes());
            body.extend_from_slice(&asset.data);
        }

        let mut flags = if let Some(bytecode) = &self.bytecode {
            if bytecode.modules.len() != self.modules.len() {
                return Err(V2PayloadError::LimitExceeded);
            }
            body.extend_from_slice(&bytecode.runtime_fingerprint);
            body.extend_from_slice(&u32_len(bytecode.entry.len())?.to_le_bytes());
            body.extend_from_slice(&bytecode.entry);
            for module_bc in &bytecode.modules {
                body.extend_from_slice(&u32_len(module_bc.len())?.to_le_bytes());
                body.extend_from_slice(module_bc);
            }
            V2_FLAG_HAS_BYTECODE
        } else {
            0_u32
        };

        if self.asset_files.iter().any(|asset| asset.executable) {
            flags |= V2_FLAG_ASSET_MODES;
            for asset in &self.asset_files {
                body.push(u8::from(asset.executable));
            }
        }

        let total_len = body
            .len()
            .checked_add(20)
            .ok_or(V2PayloadError::LengthOverflow)?;
        if total_len > MAX_PAYLOAD_BYTES {
            return Err(V2PayloadError::LimitExceeded);
        }

        let checksum = crc32_ieee(&body);
        let mut output = Vec::with_capacity(total_len);
        output.extend_from_slice(&V2_PAYLOAD_MAGIC);
        output.extend_from_slice(&V2_PAYLOAD_VERSION.to_le_bytes());
        output.extend_from_slice(&flags.to_le_bytes());
        output.extend_from_slice(&checksum.to_le_bytes());
        output.extend_from_slice(&body);
        Ok(output)
    }

    /// Decode and verify an encoded [`V2Payload`].
    ///
    /// # Errors
    /// Returns [`V2PayloadError`] on invalid magic, version, flags, checksum,
    /// truncation, trailing bytes, invalid UTF-8, or exceeded limits.
    pub fn decode(bytes: &[u8]) -> Result<Self, V2PayloadError> {
        if bytes.len() > MAX_PAYLOAD_BYTES {
            return Err(V2PayloadError::LimitExceeded);
        }
        if bytes.len() < V2_PAYLOAD_HEADER_SIZE {
            return Err(V2PayloadError::TooShort);
        }
        if bytes.get(..8) != Some(V2_PAYLOAD_MAGIC.as_slice()) {
            return Err(V2PayloadError::InvalidMagic);
        }
        let version = read_u32_le(bytes, 8).ok_or(V2PayloadError::TooShort)?;
        if version != V2_PAYLOAD_VERSION {
            return Err(V2PayloadError::UnsupportedVersion { version });
        }
        let flags = read_u32_le(bytes, 12).ok_or(V2PayloadError::TooShort)?;
        if flags & !(V2_FLAG_HAS_BYTECODE | V2_FLAG_ASSET_MODES) != 0 {
            return Err(V2PayloadError::UnsupportedFlags { flags });
        }
        let expected_crc = read_u32_le(bytes, 16).ok_or(V2PayloadError::TooShort)?;
        let body = bytes.get(20..).ok_or(V2PayloadError::TooShort)?;
        if crc32_ieee(body) != expected_crc {
            return Err(V2PayloadError::ChecksumMismatch);
        }

        let mut cursor = Cursor::new(body);
        let entry_name_len = cursor.read_usize_u32()?;
        let entry_source_len = cursor.read_usize_u32()?;
        let module_count = cursor.read_usize_u32()?;
        let asset_dir_count = cursor.read_usize_u32()?;
        let asset_file_count = cursor.read_usize_u32()?;
        if module_count > MAX_MODULES
            || asset_dir_count > MAX_ASSET_DIRS
            || asset_file_count > MAX_ASSET_FILES
        {
            return Err(V2PayloadError::LimitExceeded);
        }

        let entry_filename = cursor.read_string(entry_name_len)?;
        let entry_source = cursor.read_string(entry_source_len)?;

        let mut modules = Vec::with_capacity(module_count);
        for _ in 0..module_count {
            let name_len = cursor.read_usize_u32()?;
            let filename_len = cursor.read_usize_u32()?;
            let source_len = cursor.read_usize_u32()?;
            let module_flags = cursor.read_u8()?;
            if module_flags > 1 {
                return Err(V2PayloadError::UnsupportedFlags {
                    flags: u32::from(module_flags),
                });
            }
            let name = cursor.read_string(name_len)?;
            let filename = cursor.read_string(filename_len)?;
            let source = cursor.read_string(source_len)?;
            modules.push(V2Module {
                name,
                filename,
                is_package: module_flags == 1,
                source,
            });
        }

        let mut asset_directories = Vec::with_capacity(asset_dir_count);
        for _ in 0..asset_dir_count {
            let path_len = cursor.read_usize_u32()?;
            asset_directories.push(cursor.read_string(path_len)?);
        }

        let mut asset_files = Vec::with_capacity(asset_file_count);
        for _ in 0..asset_file_count {
            let path_len = cursor.read_usize_u32()?;
            let data_len = cursor.read_usize_u32()?;
            let path = cursor.read_string(path_len)?;
            let data = cursor.read_bytes(data_len)?.to_vec();
            asset_files.push(V2AssetFile {
                path,
                data,
                executable: false,
            });
        }

        let bytecode = if flags & V2_FLAG_HAS_BYTECODE != 0 {
            Some(decode_bytecode(&mut cursor, module_count)?)
        } else {
            None
        };

        if flags & V2_FLAG_ASSET_MODES != 0 {
            decode_asset_modes(&mut cursor, &mut asset_files)?;
        }

        if !cursor.is_empty() {
            return Err(V2PayloadError::TrailingBytes);
        }

        Ok(Self {
            entry_filename,
            entry_source,
            modules,
            asset_directories,
            asset_files,
            bytecode,
        })
    }

    #[must_use]
    pub const fn has_assets(&self) -> bool {
        !self.asset_directories.is_empty() || !self.asset_files.is_empty()
    }
}

fn decode_asset_modes(
    cursor: &mut Cursor<'_>,
    asset_files: &mut [V2AssetFile],
) -> Result<(), V2PayloadError> {
    for asset in asset_files {
        let mode_flag = cursor.read_u8()?;
        if mode_flag > 1 {
            return Err(V2PayloadError::UnsupportedFlags {
                flags: u32::from(mode_flag),
            });
        }
        asset.executable = mode_flag == 1;
    }
    Ok(())
}

fn decode_bytecode(
    cursor: &mut Cursor<'_>,
    module_count: usize,
) -> Result<V2Bytecode, V2PayloadError> {
    let runtime_fingerprint: [u8; 32] = cursor
        .read_bytes(32)?
        .try_into()
        .map_err(|_| V2PayloadError::Truncated)?;
    let entry_len = cursor.read_usize_u32()?;
    let entry = cursor.read_bytes(entry_len)?.to_vec();
    let mut module_bytecodes = Vec::with_capacity(module_count);
    for _ in 0..module_count {
        let len = cursor.read_usize_u32()?;
        module_bytecodes.push(cursor.read_bytes(len)?.to_vec());
    }
    Ok(V2Bytecode {
        runtime_fingerprint,
        entry,
        modules: module_bytecodes,
    })
}

struct Cursor<'a> {
    remaining: &'a [u8],
}

impl<'a> Cursor<'a> {
    const fn new(remaining: &'a [u8]) -> Self {
        Self { remaining }
    }

    const fn is_empty(&self) -> bool {
        self.remaining.is_empty()
    }

    fn read_bytes(&mut self, length: usize) -> Result<&'a [u8], V2PayloadError> {
        let (head, tail) = self
            .remaining
            .split_at_checked(length)
            .ok_or(V2PayloadError::Truncated)?;
        self.remaining = tail;
        Ok(head)
    }

    fn read_u8(&mut self) -> Result<u8, V2PayloadError> {
        let bytes = self.read_bytes(1)?;
        bytes.first().copied().ok_or(V2PayloadError::Truncated)
    }

    fn read_u32(&mut self) -> Result<u32, V2PayloadError> {
        let bytes: [u8; 4] = self
            .read_bytes(4)?
            .try_into()
            .map_err(|_| V2PayloadError::Truncated)?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn read_usize_u32(&mut self) -> Result<usize, V2PayloadError> {
        usize::try_from(self.read_u32()?).map_err(|_| V2PayloadError::LengthOverflow)
    }

    fn read_string(&mut self, length: usize) -> Result<String, V2PayloadError> {
        let bytes = self.read_bytes(length)?;
        core::str::from_utf8(bytes)
            .map(String::from)
            .map_err(|_| V2PayloadError::InvalidUtf8)
    }
}

fn u32_len(length: usize) -> Result<u32, V2PayloadError> {
    u32::try_from(length).map_err(|_| V2PayloadError::LengthOverflow)
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let end = offset.checked_add(2)?;
    let slice: [u8; 2] = bytes.get(offset..end)?.try_into().ok()?;
    Some(u16::from_le_bytes(slice))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice: [u8; 4] = bytes.get(offset..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(slice))
}

fn read_u64_le(bytes: &[u8], offset: usize) -> Option<u64> {
    let end = offset.checked_add(8)?;
    let slice: [u8; 8] = bytes.get(offset..end)?.try_into().ok()?;
    Some(u64::from_le_bytes(slice))
}

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0_u32; 256];
    let mut index = 0_u32;
    while index < 256 {
        let mut crc = index;
        let mut bit = 0;
        while bit < 8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
            bit += 1;
        }
        #[expect(
            clippy::as_conversions,
            clippy::indexing_slicing,
            reason = "Const table initialization iterates index in 0..256 over a 256-element array"
        )]
        {
            table[index as usize] = crc;
        }
        index += 1;
    }
    table
};

/// Compute the IEEE 802.3 CRC-32 checksum of `data`.
#[must_use]
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for &byte in data {
        let low = crc.to_le_bytes()[0] ^ byte;
        if let Some(&entry) = CRC32_TABLE.get(usize::from(low)) {
            crc = (crc >> 8) ^ entry;
        }
    }
    !crc
}
