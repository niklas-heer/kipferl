//! Mach-O 64-bit section injection and ad-hoc code signing for Kipferl v2 apps.
//!
//! Writes the embedded payload into a proper Mach-O segment (`__KIPFERL`) and
//! section (`__payload`) positioned directly before `__LINKEDIT`, shifts all
//! `__LINKEDIT` offsets across load commands, and emits a SHA-256 ad-hoc code
//! signature (`LC_CODE_SIGNATURE`, `CodeDirectory` v0x20400) for both ARM64 and
//! `x86_64` Mach-O executables without shelling out to `codesign`.

use alloc::vec::Vec;
use core::error::Error;
use core::fmt;

use crate::v2::{V2_MACHO_SECTION, V2_MACHO_SEGMENT};

const MH_MAGIC_64: u32 = 0xfeed_facf;
const MH_EXECUTE: u32 = 0x2;
const CPU_TYPE_X86_64: u32 = 0x0100_0007;
const CPU_TYPE_ARM64: u32 = 0x0100_000c;

const HEADER_SIZE: usize = 32;
const SEGMENT_CMD_SIZE: usize = 72;
const SECTION_SIZE: usize = 80;
const SEGMENT_WITH_ONE_SECTION_SIZE: usize = SEGMENT_CMD_SIZE + SECTION_SIZE;
const LINKEDIT_DATA_CMD_SIZE: usize = 16;

const LC_SYMTAB: u32 = 0x2;
const LC_DYSYMTAB: u32 = 0xb;
const LC_SEGMENT_64: u32 = 0x19;
const LC_CODE_SIGNATURE: u32 = 0x1d;
const LC_DYLD_INFO: u32 = 0x22;
const LC_FUNCTION_STARTS: u32 = 0x26;
const LC_DATA_IN_CODE: u32 = 0x29;
const LC_DYLIB_CODE_SIGN_DRS: u32 = 0x2b;
const LC_LINKER_OPTIMIZATION_HINT: u32 = 0x2d;
const LC_ATOM_INFO: u32 = 0x36;
const LC_FUNCTION_VARIANTS: u32 = 0x37;
const LC_FUNCTION_VARIANT_FIXUPS: u32 = 0x38;
const LC_DYLD_INFO_ONLY: u32 = 0x8000_0022;
const LC_DYLD_EXPORTS_TRIE: u32 = 0x8000_0033;
const LC_DYLD_CHAINED_FIXUPS: u32 = 0x8000_0034;

const VM_PROT_READ: u32 = 0x1;

const CSMAGIC_CODEDIRECTORY: u32 = 0xfade_0c02;
const CSMAGIC_EMBEDDED_SIGNATURE: u32 = 0xfade_0cc0;
const CSSLOT_CODEDIRECTORY: u32 = 0;
const CS_CD_VERSION: u32 = 0x0002_0400;
const CS_FLAGS_ADHOC_LINKER_SIGNED: u32 = 0x0002_0002;
const CS_HASH_TYPE_SHA256: u8 = 2;
const CS_HASH_SIZE_SHA256: u8 = 32;
const CS_PAGE_SHIFT: u8 = 12;
const CS_PAGE_SIZE: usize = 1 << 12;
const CS_EXECSEG_MAIN_BINARY: u64 = 1;
const CS_SUPERBLOB_HEADER_SIZE: usize = 24;
const CS_CODEDIRECTORY_HEADER_SIZE: usize = 88;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MachoError {
    NotMacho64,
    UnsupportedCpu { cputype: u32 },
    NotExecutable { filetype: u32 },
    Truncated,
    InvalidLoadCommand,
    MissingTextSegment,
    MissingLinkeditSegment,
    InvalidExistingKipferlSegment,
    InsufficientHeaderPadding { available: usize, needed: usize },
    SizeOverflow,
    InvalidSignature(&'static str),
}

impl fmt::Display for MachoError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotMacho64 => formatter.write_str("binary is not a 64-bit little-endian Mach-O"),
            Self::UnsupportedCpu { cputype } => {
                write!(formatter, "unsupported Mach-O CPU type {cputype:#x}")
            }
            Self::NotExecutable { filetype } => {
                write!(formatter, "Mach-O file type {filetype:#x} is not MH_EXECUTE")
            }
            Self::Truncated => formatter.write_str("Mach-O binary is truncated"),
            Self::InvalidLoadCommand => formatter.write_str("invalid Mach-O load command"),
            Self::MissingTextSegment => formatter.write_str("Mach-O binary has no __TEXT segment"),
            Self::MissingLinkeditSegment => {
                formatter.write_str("Mach-O binary has no __LINKEDIT segment")
            }
            Self::InvalidExistingKipferlSegment => formatter.write_str(
                "existing __KIPFERL segment must sit immediately before __LINKEDIT with one __payload section",
            ),
            Self::InsufficientHeaderPadding { available, needed } => write!(
                formatter,
                "Mach-O header has only {available} bytes of padding before the first section (need {needed}); rebuild the macOS runtime with Kipferl 0.10 or -Wl,-headerpad,256"
            ),
            Self::SizeOverflow => formatter.write_str("Mach-O offset or size overflow"),
            Self::InvalidSignature(reason) => write!(formatter, "invalid Mach-O signature: {reason}"),
        }
    }
}

impl Error for MachoError {}

/// Summary of the Mach-O layout inspected from a binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachoLayout {
    pub cputype: u32,
    pub ncmds: u32,
    pub sizeofcmds: u32,
    pub first_section_offset: usize,
    pub free_header_space: usize,
    pub has_kipferl_segment: bool,
    pub has_code_signature: bool,
    pub code_signature_offset: Option<u32>,
    pub code_signature_size: Option<u32>,
    pub linkedit_fileoff: u64,
    pub linkedit_filesize: u64,
    pub linkedit_vmaddr: u64,
    pub linkedit_vmsize: u64,
}

#[derive(Debug, Clone, Copy)]
struct CommandSpan {
    cmd: u32,
    offset: usize,
    size: usize,
}

#[derive(Debug, Clone, Copy)]
struct SegmentInfo {
    cmd_index: usize,
    vmaddr: u64,
    vmsize: u64,
    fileoff: u64,
    filesize: u64,
    nsects: u32,
}

#[derive(Debug, Clone, Copy)]
struct CodeSigInfo {
    dataoff: u32,
    datasize: u32,
}

struct ParsedMacho {
    cputype: u32,
    ncmds: u32,
    sizeofcmds: u32,
    commands: Vec<CommandSpan>,
    first_section_offset: usize,
    free_header_space: usize,
    text: SegmentInfo,
    linkedit: SegmentInfo,
    kipferl: Option<SegmentInfo>,
    code_sig: Option<CodeSigInfo>,
}

struct InjectionPlan {
    page_size: u64,
    payload_seg_fileoff: u64,
    payload_seg_vmaddr: u64,
    payload_seg_size: u64,
    reuse_kipferl: bool,
    insert_segment: bool,
    append_signature: bool,
    extra_header_bytes: usize,
    new_linkedit_fileoff: u64,
    new_linkedit_vmaddr: u64,
    linkedit_body_len: u64,
    file_delta: i128,
}

struct BuiltCommands {
    bytes: Vec<u8>,
    ncmds: u32,
    sizeofcmds: u32,
    linkedit_pos: usize,
    code_sig_pos: usize,
}

/// Inspect a 64-bit Mach-O executable's header and key segments.
///
/// # Errors
/// Returns [`MachoError`] if `binary` is not a valid 64-bit little-endian
/// Mach-O executable.
pub fn inspect(binary: &[u8]) -> Result<MachoLayout, MachoError> {
    let parsed = parse_macho(binary)?;
    Ok(MachoLayout {
        cputype: parsed.cputype,
        ncmds: parsed.ncmds,
        sizeofcmds: parsed.sizeofcmds,
        first_section_offset: parsed.first_section_offset,
        free_header_space: parsed.free_header_space,
        has_kipferl_segment: parsed.kipferl.is_some(),
        has_code_signature: parsed.code_sig.is_some(),
        code_signature_offset: parsed.code_sig.map(|sig| sig.dataoff),
        code_signature_size: parsed.code_sig.map(|sig| sig.datasize),
        linkedit_fileoff: parsed.linkedit.fileoff,
        linkedit_filesize: parsed.linkedit.filesize,
        linkedit_vmaddr: parsed.linkedit.vmaddr,
        linkedit_vmsize: parsed.linkedit.vmsize,
    })
}

/// Read the raw bytes of a Mach-O section by segment and section name.
///
/// # Errors
/// Returns [`MachoError`] if `binary` is malformed.
pub fn read_section<'a>(
    binary: &'a [u8],
    segment_name: &str,
    section_name: &str,
) -> Result<Option<&'a [u8]>, MachoError> {
    let parsed = parse_macho(binary)?;
    for command in &parsed.commands {
        if command.cmd != LC_SEGMENT_64 {
            continue;
        }
        let cmd_bytes = slice_range(binary, command.offset, command.size)?;
        if fixed_cstr(cmd_bytes, 8)? != segment_name {
            continue;
        }
        let nsects =
            usize::try_from(read_u32(cmd_bytes, 64)?).map_err(|_| MachoError::SizeOverflow)?;
        for index in 0..nsects {
            let section_offset = SEGMENT_CMD_SIZE
                .checked_add(
                    index
                        .checked_mul(SECTION_SIZE)
                        .ok_or(MachoError::SizeOverflow)?,
                )
                .ok_or(MachoError::SizeOverflow)?;
            let section = slice_range(cmd_bytes, section_offset, SECTION_SIZE)?;
            if fixed_cstr(section, 0)? == section_name {
                let size = usize::try_from(read_u64(section, 40)?)
                    .map_err(|_| MachoError::SizeOverflow)?;
                let offset = usize::try_from(read_u32(section, 48)?)
                    .map_err(|_| MachoError::SizeOverflow)?;
                return Ok(Some(slice_range(binary, offset, size)?));
            }
        }
    }
    Ok(None)
}

/// Inject `payload` into `__KIPFERL,__payload` of a 64-bit Mach-O executable
/// (ARM64 or `x86_64`) and write a fresh SHA-256 ad-hoc code signature.
///
/// # Errors
/// Returns [`MachoError`] if `binary` is malformed, lacks header padding when
/// creating a new segment or signature command, or overflows Mach-O bounds.
pub fn inject_and_sign<F>(
    binary: &[u8],
    payload: &[u8],
    identifier: &str,
    sha256: F,
) -> Result<Vec<u8>, MachoError>
where
    F: Fn(&[u8]) -> [u8; 32],
{
    let parsed = parse_macho(binary)?;
    let plan = plan_injection(binary, &parsed, payload.len())?;
    let commands = build_updated_commands(binary, &parsed, &plan, payload.len())?;
    let mut output = assemble_unsigned_image(binary, &parsed, &plan, &commands, payload)?;
    append_ad_hoc_signature(&mut output, &parsed, &plan, &commands, identifier, sha256)?;
    Ok(output)
}

fn plan_injection(
    binary: &[u8],
    parsed: &ParsedMacho,
    payload_len: usize,
) -> Result<InjectionPlan, MachoError> {
    let page_size = match parsed.cputype {
        CPU_TYPE_ARM64 => 0x4000_u64,
        CPU_TYPE_X86_64 => 0x1000_u64,
        cputype => return Err(MachoError::UnsupportedCpu { cputype }),
    };

    let payload_len_u64 = u64::try_from(payload_len).map_err(|_| MachoError::SizeOverflow)?;
    let payload_seg_size = align_up(payload_len_u64.max(1), page_size)?;

    let (payload_seg_fileoff, payload_seg_vmaddr, reuse_kipferl) =
        if let Some(existing) = parsed.kipferl {
            let expected_end = existing
                .fileoff
                .checked_add(existing.filesize)
                .ok_or(MachoError::SizeOverflow)?;
            if existing.nsects != 1 || expected_end != parsed.linkedit.fileoff {
                return Err(MachoError::InvalidExistingKipferlSegment);
            }
            let cmd = parsed
                .commands
                .get(existing.cmd_index)
                .ok_or(MachoError::InvalidLoadCommand)?;
            let cmd_bytes = slice_range(binary, cmd.offset, cmd.size)?;
            let sect_bytes = slice_range(cmd_bytes, SEGMENT_CMD_SIZE, SECTION_SIZE)?;
            if fixed_cstr(sect_bytes, 0)? != V2_MACHO_SECTION {
                return Err(MachoError::InvalidExistingKipferlSegment);
            }
            (existing.fileoff, existing.vmaddr, true)
        } else {
            (parsed.linkedit.fileoff, parsed.linkedit.vmaddr, false)
        };

    let insert_segment = !reuse_kipferl;
    let append_signature = parsed.code_sig.is_none();
    let extra_header_bytes = (if insert_segment {
        SEGMENT_WITH_ONE_SECTION_SIZE
    } else {
        0
    })
    .checked_add(if append_signature {
        LINKEDIT_DATA_CMD_SIZE
    } else {
        0
    })
    .ok_or(MachoError::SizeOverflow)?;

    if parsed.free_header_space < extra_header_bytes {
        return Err(MachoError::InsufficientHeaderPadding {
            available: parsed.free_header_space,
            needed: extra_header_bytes,
        });
    }

    let linkedit_body_len = if let Some(sig) = parsed.code_sig {
        let sig_off = u64::from(sig.dataoff);
        if sig_off < parsed.linkedit.fileoff {
            return Err(MachoError::InvalidSignature(
                "existing LC_CODE_SIGNATURE precedes __LINKEDIT",
            ));
        }
        sig_off
            .checked_sub(parsed.linkedit.fileoff)
            .ok_or(MachoError::SizeOverflow)?
    } else {
        parsed.linkedit.filesize
    };

    let new_linkedit_fileoff = payload_seg_fileoff
        .checked_add(payload_seg_size)
        .ok_or(MachoError::SizeOverflow)?;
    let new_linkedit_vmaddr = payload_seg_vmaddr
        .checked_add(payload_seg_size)
        .ok_or(MachoError::SizeOverflow)?;
    let file_delta = i128::from(new_linkedit_fileoff)
        .checked_sub(i128::from(parsed.linkedit.fileoff))
        .ok_or(MachoError::SizeOverflow)?;

    Ok(InjectionPlan {
        page_size,
        payload_seg_fileoff,
        payload_seg_vmaddr,
        payload_seg_size,
        reuse_kipferl,
        insert_segment,
        append_signature,
        extra_header_bytes,
        new_linkedit_fileoff,
        new_linkedit_vmaddr,
        linkedit_body_len,
        file_delta,
    })
}

fn build_updated_commands(
    binary: &[u8],
    parsed: &ParsedMacho,
    plan: &InjectionPlan,
    payload_len: usize,
) -> Result<BuiltCommands, MachoError> {
    let payload_len_u64 = u64::try_from(payload_len).map_err(|_| MachoError::SizeOverflow)?;
    let kipferl_cmd_bytes = encode_kipferl_segment(
        plan.payload_seg_vmaddr,
        plan.payload_seg_size,
        plan.payload_seg_fileoff,
        plan.payload_seg_size,
        payload_len_u64,
    )?;

    let ncmds = parsed
        .ncmds
        .checked_add(u32::from(plan.insert_segment))
        .and_then(|value| value.checked_add(u32::from(plan.append_signature)))
        .ok_or(MachoError::SizeOverflow)?;
    let extra_u32 = u32::try_from(plan.extra_header_bytes).map_err(|_| MachoError::SizeOverflow)?;
    let sizeofcmds = parsed
        .sizeofcmds
        .checked_add(extra_u32)
        .ok_or(MachoError::SizeOverflow)?;

    let mut bytes =
        Vec::with_capacity(usize::try_from(sizeofcmds).map_err(|_| MachoError::SizeOverflow)?);
    let mut linkedit_pos = None;
    let mut code_sig_pos = None;

    for (index, command) in parsed.commands.iter().enumerate() {
        if plan.reuse_kipferl && parsed.kipferl.is_some_and(|seg| seg.cmd_index == index) {
            bytes.extend_from_slice(&kipferl_cmd_bytes);
            continue;
        }
        if index == parsed.linkedit.cmd_index {
            if plan.insert_segment {
                bytes.extend_from_slice(&kipferl_cmd_bytes);
            }
            linkedit_pos = Some(
                HEADER_SIZE
                    .checked_add(bytes.len())
                    .ok_or(MachoError::SizeOverflow)?,
            );
            let mut seg_bytes = slice_range(binary, command.offset, command.size)?.to_vec();
            write_u64(&mut seg_bytes, 24, plan.new_linkedit_vmaddr)?;
            write_u64(&mut seg_bytes, 40, plan.new_linkedit_fileoff)?;
            bytes.extend_from_slice(&seg_bytes);
            continue;
        }
        if command.cmd == LC_CODE_SIGNATURE {
            code_sig_pos = Some(
                HEADER_SIZE
                    .checked_add(bytes.len())
                    .ok_or(MachoError::SizeOverflow)?,
            );
            bytes.extend_from_slice(slice_range(binary, command.offset, command.size)?);
            continue;
        }
        let mut cmd_bytes = slice_range(binary, command.offset, command.size)?.to_vec();
        shift_linkedit_references(
            command.cmd,
            &mut cmd_bytes,
            parsed.linkedit.fileoff,
            parsed.linkedit.filesize,
            plan.file_delta,
        )?;
        bytes.extend_from_slice(&cmd_bytes);
    }

    if plan.append_signature {
        code_sig_pos = Some(
            HEADER_SIZE
                .checked_add(bytes.len())
                .ok_or(MachoError::SizeOverflow)?,
        );
        let mut sig_cmd = [0_u8; LINKEDIT_DATA_CMD_SIZE];
        write_u32(&mut sig_cmd, 0, LC_CODE_SIGNATURE)?;
        write_u32(
            &mut sig_cmd,
            4,
            u32::try_from(LINKEDIT_DATA_CMD_SIZE).map_err(|_| MachoError::SizeOverflow)?,
        )?;
        bytes.extend_from_slice(&sig_cmd);
    }

    Ok(BuiltCommands {
        bytes,
        ncmds,
        sizeofcmds,
        linkedit_pos: linkedit_pos.ok_or(MachoError::MissingLinkeditSegment)?,
        code_sig_pos: code_sig_pos.ok_or(MachoError::InvalidLoadCommand)?,
    })
}

fn assemble_unsigned_image(
    binary: &[u8],
    parsed: &ParsedMacho,
    plan: &InjectionPlan,
    commands: &BuiltCommands,
    payload: &[u8],
) -> Result<Vec<u8>, MachoError> {
    let new_header_end = HEADER_SIZE
        .checked_add(commands.bytes.len())
        .ok_or(MachoError::SizeOverflow)?;
    let header_pad_len = parsed
        .first_section_offset
        .checked_sub(new_header_end)
        .ok_or(MachoError::InsufficientHeaderPadding {
            available: parsed.free_header_space,
            needed: plan.extra_header_bytes,
        })?;

    let prefix_end =
        usize::try_from(plan.payload_seg_fileoff).map_err(|_| MachoError::SizeOverflow)?;
    let body_prefix = slice_range(
        binary,
        parsed.first_section_offset,
        prefix_end
            .checked_sub(parsed.first_section_offset)
            .ok_or(MachoError::Truncated)?,
    )?;

    let payload_seg_usize =
        usize::try_from(plan.payload_seg_size).map_err(|_| MachoError::SizeOverflow)?;
    let payload_pad_len = payload_seg_usize
        .checked_sub(payload.len())
        .ok_or(MachoError::SizeOverflow)?;

    let linkedit_start =
        usize::try_from(parsed.linkedit.fileoff).map_err(|_| MachoError::SizeOverflow)?;
    let linkedit_body_usize =
        usize::try_from(plan.linkedit_body_len).map_err(|_| MachoError::SizeOverflow)?;
    let linkedit_body = slice_range(binary, linkedit_start, linkedit_body_usize)?;

    let pre_sig_unaligned = plan
        .new_linkedit_fileoff
        .checked_add(plan.linkedit_body_len)
        .ok_or(MachoError::SizeOverflow)?;
    let sig_offset_u64 = align_up(pre_sig_unaligned, 16)?;
    let align_pad_len = usize::try_from(
        sig_offset_u64
            .checked_sub(pre_sig_unaligned)
            .ok_or(MachoError::SizeOverflow)?,
    )
    .map_err(|_| MachoError::SizeOverflow)?;

    let mut header = slice_range(binary, 0, HEADER_SIZE)?.to_vec();
    write_u32(&mut header, 16, commands.ncmds)?;
    write_u32(&mut header, 20, commands.sizeofcmds)?;

    let sig_offset_usize = usize::try_from(sig_offset_u64).map_err(|_| MachoError::SizeOverflow)?;
    let mut output = Vec::with_capacity(sig_offset_usize);
    output.extend_from_slice(&header);
    output.extend_from_slice(&commands.bytes);
    output.resize(
        output
            .len()
            .checked_add(header_pad_len)
            .ok_or(MachoError::SizeOverflow)?,
        0,
    );
    output.extend_from_slice(body_prefix);
    output.extend_from_slice(payload);
    output.resize(
        output
            .len()
            .checked_add(payload_pad_len)
            .ok_or(MachoError::SizeOverflow)?,
        0,
    );
    output.extend_from_slice(linkedit_body);
    output.resize(
        output
            .len()
            .checked_add(align_pad_len)
            .ok_or(MachoError::SizeOverflow)?,
        0,
    );

    if output.len() != sig_offset_usize {
        return Err(MachoError::SizeOverflow);
    }
    Ok(output)
}

fn append_ad_hoc_signature<F>(
    output: &mut Vec<u8>,
    parsed: &ParsedMacho,
    plan: &InjectionPlan,
    commands: &BuiltCommands,
    identifier: &str,
    sha256: F,
) -> Result<(), MachoError>
where
    F: Fn(&[u8]) -> [u8; 32],
{
    let sig_offset_usize = output.len();
    let sig_offset_u64 = u64::try_from(sig_offset_usize).map_err(|_| MachoError::SizeOverflow)?;
    let ident_bytes = sanitized_identifier(identifier);
    let n_code_slots = sig_offset_usize.div_ceil(CS_PAGE_SIZE);
    let hash_offset_usize = usize::try_from(align_up(
        u64::try_from(
            CS_CODEDIRECTORY_HEADER_SIZE
                .checked_add(ident_bytes.len())
                .ok_or(MachoError::SizeOverflow)?,
        )
        .map_err(|_| MachoError::SizeOverflow)?,
        8,
    )?)
    .map_err(|_| MachoError::SizeOverflow)?;
    let hashes_len = n_code_slots
        .checked_mul(usize::from(CS_HASH_SIZE_SHA256))
        .ok_or(MachoError::SizeOverflow)?;
    let cd_length_usize = hash_offset_usize
        .checked_add(hashes_len)
        .ok_or(MachoError::SizeOverflow)?;
    let sb_length_usize = CS_SUPERBLOB_HEADER_SIZE
        .checked_add(cd_length_usize)
        .ok_or(MachoError::SizeOverflow)?;
    let sig_datasize_u64 = align_up(
        u64::try_from(sb_length_usize).map_err(|_| MachoError::SizeOverflow)?,
        16,
    )?;
    let sig_datasize_usize =
        usize::try_from(sig_datasize_u64).map_err(|_| MachoError::SizeOverflow)?;

    let new_linkedit_filesize = sig_offset_u64
        .checked_add(sig_datasize_u64)
        .and_then(|end| end.checked_sub(plan.new_linkedit_fileoff))
        .ok_or(MachoError::SizeOverflow)?;
    let new_linkedit_vmsize = align_up(new_linkedit_filesize, plan.page_size)?;

    // Patch LC_SEGMENT_64 __LINKEDIT and LC_CODE_SIGNATURE BEFORE hashing page 0.
    write_u64(
        output,
        commands
            .linkedit_pos
            .checked_add(32)
            .ok_or(MachoError::SizeOverflow)?,
        new_linkedit_vmsize,
    )?;
    write_u64(
        output,
        commands
            .linkedit_pos
            .checked_add(48)
            .ok_or(MachoError::SizeOverflow)?,
        new_linkedit_filesize,
    )?;
    write_u32(
        output,
        commands
            .code_sig_pos
            .checked_add(8)
            .ok_or(MachoError::SizeOverflow)?,
        u32::try_from(sig_offset_u64).map_err(|_| MachoError::SizeOverflow)?,
    )?;
    write_u32(
        output,
        commands
            .code_sig_pos
            .checked_add(12)
            .ok_or(MachoError::SizeOverflow)?,
        u32::try_from(sig_datasize_u64).map_err(|_| MachoError::SizeOverflow)?,
    )?;

    let mut signature = Vec::with_capacity(sig_datasize_usize);
    encode_signature_header(
        &mut signature,
        sb_length_usize,
        cd_length_usize,
        hash_offset_usize,
        n_code_slots,
        sig_offset_u64,
        &parsed.text,
        &ident_bytes,
    )?;

    for page in output.chunks(CS_PAGE_SIZE) {
        signature.extend_from_slice(&sha256(page));
    }
    signature.resize(sig_datasize_usize, 0);
    output.extend_from_slice(&signature);
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "Encodes the fixed Mach-O SuperBlob and CodeDirectory header fields explicitly without allocating a temporary parameter struct"
)]
fn encode_signature_header(
    signature: &mut Vec<u8>,
    sb_length_usize: usize,
    cd_length_usize: usize,
    hash_offset_usize: usize,
    n_code_slots: usize,
    sig_offset_u64: u64,
    text: &SegmentInfo,
    ident_bytes: &[u8],
) -> Result<(), MachoError> {
    signature.extend_from_slice(&CSMAGIC_EMBEDDED_SIGNATURE.to_be_bytes());
    signature.extend_from_slice(
        &u32::try_from(sb_length_usize)
            .map_err(|_| MachoError::SizeOverflow)?
            .to_be_bytes(),
    );
    signature.extend_from_slice(&1_u32.to_be_bytes());
    signature.extend_from_slice(&CSSLOT_CODEDIRECTORY.to_be_bytes());
    signature.extend_from_slice(
        &u32::try_from(CS_SUPERBLOB_HEADER_SIZE)
            .map_err(|_| MachoError::SizeOverflow)?
            .to_be_bytes(),
    );
    signature.extend_from_slice(&0_u32.to_be_bytes());

    let (code_limit_32, code_limit_64) =
        u32::try_from(sig_offset_u64).map_or((0_u32, sig_offset_u64), |limit| (limit, 0_u64));
    signature.extend_from_slice(&CSMAGIC_CODEDIRECTORY.to_be_bytes());
    signature.extend_from_slice(
        &u32::try_from(cd_length_usize)
            .map_err(|_| MachoError::SizeOverflow)?
            .to_be_bytes(),
    );
    signature.extend_from_slice(&CS_CD_VERSION.to_be_bytes());
    signature.extend_from_slice(&CS_FLAGS_ADHOC_LINKER_SIGNED.to_be_bytes());
    signature.extend_from_slice(
        &u32::try_from(hash_offset_usize)
            .map_err(|_| MachoError::SizeOverflow)?
            .to_be_bytes(),
    );
    signature.extend_from_slice(
        &u32::try_from(CS_CODEDIRECTORY_HEADER_SIZE)
            .map_err(|_| MachoError::SizeOverflow)?
            .to_be_bytes(),
    );
    signature.extend_from_slice(&0_u32.to_be_bytes());
    signature.extend_from_slice(
        &u32::try_from(n_code_slots)
            .map_err(|_| MachoError::SizeOverflow)?
            .to_be_bytes(),
    );
    signature.extend_from_slice(&code_limit_32.to_be_bytes());
    signature.push(CS_HASH_SIZE_SHA256);
    signature.push(CS_HASH_TYPE_SHA256);
    signature.push(0);
    signature.push(CS_PAGE_SHIFT);
    signature.extend_from_slice(&0_u32.to_be_bytes());
    signature.extend_from_slice(&0_u32.to_be_bytes());
    signature.extend_from_slice(&0_u32.to_be_bytes());
    signature.extend_from_slice(&0_u32.to_be_bytes());
    signature.extend_from_slice(&code_limit_64.to_be_bytes());
    signature.extend_from_slice(&text.fileoff.to_be_bytes());
    signature.extend_from_slice(&text.filesize.to_be_bytes());
    signature.extend_from_slice(&CS_EXECSEG_MAIN_BINARY.to_be_bytes());

    signature.extend_from_slice(ident_bytes);
    let ident_pad = hash_offset_usize
        .checked_sub(
            CS_CODEDIRECTORY_HEADER_SIZE
                .checked_add(ident_bytes.len())
                .ok_or(MachoError::SizeOverflow)?,
        )
        .ok_or(MachoError::SizeOverflow)?;
    signature.resize(
        signature
            .len()
            .checked_add(ident_pad)
            .ok_or(MachoError::SizeOverflow)?,
        0,
    );
    Ok(())
}

/// Verify the structural integrity and every SHA-256 page hash of an ad-hoc
/// `LC_CODE_SIGNATURE` on a 64-bit Mach-O executable.
///
/// # Errors
/// Returns [`MachoError`] if the Mach-O headers, `__LINKEDIT` bounds,
/// `SuperBlob`, `CodeDirectory`, or any page hash fails verification.
pub fn verify_ad_hoc_signature<F>(binary: &[u8], sha256: F) -> Result<(), MachoError>
where
    F: Fn(&[u8]) -> [u8; 32],
{
    let parsed = parse_macho(binary)?;
    let sig_cmd = parsed
        .code_sig
        .ok_or(MachoError::InvalidSignature("missing LC_CODE_SIGNATURE"))?;
    let sig_off = usize::try_from(sig_cmd.dataoff).map_err(|_| MachoError::SizeOverflow)?;
    let sig_size = usize::try_from(sig_cmd.datasize).map_err(|_| MachoError::SizeOverflow)?;
    let sig_end = sig_off
        .checked_add(sig_size)
        .ok_or(MachoError::SizeOverflow)?;
    if sig_end != binary.len() {
        return Err(MachoError::InvalidSignature(
            "signature does not end at EOF",
        ));
    }
    let linkedit_end = parsed
        .linkedit
        .fileoff
        .checked_add(parsed.linkedit.filesize)
        .ok_or(MachoError::SizeOverflow)?;
    if linkedit_end != u64::try_from(binary.len()).map_err(|_| MachoError::SizeOverflow)? {
        return Err(MachoError::InvalidSignature(
            "__LINKEDIT filesize does not match EOF",
        ));
    }

    let sig = slice_range(binary, sig_off, sig_size)?;
    if read_u32_be(sig, 0)? != CSMAGIC_EMBEDDED_SIGNATURE {
        return Err(MachoError::InvalidSignature("invalid SuperBlob magic"));
    }
    let sb_len = usize::try_from(read_u32_be(sig, 4)?).map_err(|_| MachoError::SizeOverflow)?;
    if sb_len > sig.len() {
        return Err(MachoError::InvalidSignature(
            "SuperBlob length exceeds LC_CODE_SIGNATURE datasize",
        ));
    }
    let count = usize::try_from(read_u32_be(sig, 8)?).map_err(|_| MachoError::SizeOverflow)?;
    let mut cd_offset = None;
    for index in 0..count {
        let entry_off = 12_usize
            .checked_add(index.checked_mul(8).ok_or(MachoError::SizeOverflow)?)
            .ok_or(MachoError::SizeOverflow)?;
        if read_u32_be(sig, entry_off)? == CSSLOT_CODEDIRECTORY {
            cd_offset = Some(
                usize::try_from(read_u32_be(
                    sig,
                    entry_off.checked_add(4).ok_or(MachoError::SizeOverflow)?,
                )?)
                .map_err(|_| MachoError::SizeOverflow)?,
            );
            break;
        }
    }
    let cd_offset = cd_offset.ok_or(MachoError::InvalidSignature("missing CodeDirectory blob"))?;
    let cd = sig.get(cd_offset..).ok_or(MachoError::InvalidSignature(
        "CodeDirectory offset out of bounds",
    ))?;
    if read_u32_be(cd, 0)? != CSMAGIC_CODEDIRECTORY {
        return Err(MachoError::InvalidSignature("invalid CodeDirectory magic"));
    }
    let cd_len = usize::try_from(read_u32_be(cd, 4)?).map_err(|_| MachoError::SizeOverflow)?;
    let cd = slice_range(cd, 0, cd_len)?;
    let hash_offset =
        usize::try_from(read_u32_be(cd, 16)?).map_err(|_| MachoError::SizeOverflow)?;
    let n_code_slots =
        usize::try_from(read_u32_be(cd, 28)?).map_err(|_| MachoError::SizeOverflow)?;
    let code_limit = usize::try_from(read_u32_be(cd, 32)?).map_err(|_| MachoError::SizeOverflow)?;
    let hash_size = *cd.get(36).ok_or(MachoError::Truncated)?;
    let hash_type = *cd.get(37).ok_or(MachoError::Truncated)?;
    let page_shift = *cd.get(39).ok_or(MachoError::Truncated)?;
    if hash_size != CS_HASH_SIZE_SHA256
        || hash_type != CS_HASH_TYPE_SHA256
        || page_shift != CS_PAGE_SHIFT
    {
        return Err(MachoError::InvalidSignature(
            "unexpected CodeDirectory hash parameters",
        ));
    }
    if code_limit != sig_off {
        return Err(MachoError::InvalidSignature(
            "codeLimit does not match signature offset",
        ));
    }
    let signed_region = slice_range(binary, 0, code_limit)?;
    if n_code_slots != signed_region.len().div_ceil(CS_PAGE_SIZE) {
        return Err(MachoError::InvalidSignature("nCodeSlots mismatch"));
    }
    for (slot, page) in signed_region.chunks(CS_PAGE_SIZE).enumerate() {
        let off = hash_offset
            .checked_add(slot.checked_mul(32).ok_or(MachoError::SizeOverflow)?)
            .ok_or(MachoError::SizeOverflow)?;
        if slice_range(cd, off, 32)? != sha256(page) {
            return Err(MachoError::InvalidSignature("page SHA-256 mismatch"));
        }
    }
    Ok(())
}

fn parse_macho(binary: &[u8]) -> Result<ParsedMacho, MachoError> {
    if binary.len() < HEADER_SIZE {
        return Err(MachoError::Truncated);
    }
    if read_u32(binary, 0)? != MH_MAGIC_64 {
        return Err(MachoError::NotMacho64);
    }
    let cputype = read_u32(binary, 4)?;
    let filetype = read_u32(binary, 12)?;
    if filetype != MH_EXECUTE {
        return Err(MachoError::NotExecutable { filetype });
    }
    let ncmds = read_u32(binary, 16)?;
    let sizeofcmds = read_u32(binary, 20)?;
    let cmds_end = HEADER_SIZE
        .checked_add(usize::try_from(sizeofcmds).map_err(|_| MachoError::SizeOverflow)?)
        .ok_or(MachoError::SizeOverflow)?;
    if cmds_end > binary.len() {
        return Err(MachoError::Truncated);
    }

    let ncmds_usize = usize::try_from(ncmds).map_err(|_| MachoError::SizeOverflow)?;
    let max_cmds = usize::try_from(sizeofcmds).map_err(|_| MachoError::SizeOverflow)? / 8;
    if ncmds_usize > max_cmds {
        return Err(MachoError::InvalidLoadCommand);
    }
    let mut commands = Vec::with_capacity(ncmds_usize);
    let mut cursor = HEADER_SIZE;
    let mut text = None;
    let mut linkedit = None;
    let mut kipferl = None;
    let mut code_sig = None;
    let mut first_section_offset: Option<usize> = None;

    for cmd_index in 0..ncmds_usize {
        let cmd = read_u32(binary, cursor)?;
        let cmdsize = usize::try_from(read_u32(
            binary,
            cursor.checked_add(4).ok_or(MachoError::SizeOverflow)?,
        )?)
        .map_err(|_| MachoError::SizeOverflow)?;
        let next = cursor
            .checked_add(cmdsize)
            .ok_or(MachoError::SizeOverflow)?;
        if cmdsize < 8 || next > cmds_end {
            return Err(MachoError::InvalidLoadCommand);
        }
        let cmd_bytes = slice_range(binary, cursor, cmdsize)?;
        if cmd == LC_SEGMENT_64 {
            let (segname, info, min_sect) = parse_segment_command(cmd_index, cmd_bytes)?;
            if let Some(sect_off) = min_sect {
                first_section_offset =
                    Some(first_section_offset.map_or(sect_off, |current| current.min(sect_off)));
            }
            if segname == "__TEXT" {
                text = Some(info);
            } else if segname == "__LINKEDIT" {
                linkedit = Some(info);
            } else if segname == V2_MACHO_SEGMENT {
                kipferl = Some(info);
            }
        } else if cmd == LC_CODE_SIGNATURE {
            if cmdsize < LINKEDIT_DATA_CMD_SIZE {
                return Err(MachoError::InvalidLoadCommand);
            }
            code_sig = Some(CodeSigInfo {
                dataoff: read_u32(cmd_bytes, 8)?,
                datasize: read_u32(cmd_bytes, 12)?,
            });
        }
        commands.push(CommandSpan {
            cmd,
            offset: cursor,
            size: cmdsize,
        });
        cursor = next;
    }

    let text = text.ok_or(MachoError::MissingTextSegment)?;
    let linkedit = linkedit.ok_or(MachoError::MissingLinkeditSegment)?;
    let first_section_offset = first_section_offset
        .unwrap_or(usize::try_from(linkedit.fileoff).map_err(|_| MachoError::SizeOverflow)?);
    let free_header_space = first_section_offset.saturating_sub(cmds_end);

    Ok(ParsedMacho {
        cputype,
        ncmds,
        sizeofcmds,
        commands,
        first_section_offset,
        free_header_space,
        text,
        linkedit,
        kipferl,
        code_sig,
    })
}

fn parse_segment_command(
    cmd_index: usize,
    cmd_bytes: &[u8],
) -> Result<(&str, SegmentInfo, Option<usize>), MachoError> {
    if cmd_bytes.len() < SEGMENT_CMD_SIZE {
        return Err(MachoError::InvalidLoadCommand);
    }
    let segname = fixed_cstr(cmd_bytes, 8)?;
    let vmaddr = read_u64(cmd_bytes, 24)?;
    let vmsize = read_u64(cmd_bytes, 32)?;
    let fileoff = read_u64(cmd_bytes, 40)?;
    let filesize = read_u64(cmd_bytes, 48)?;
    let nsects = read_u32(cmd_bytes, 64)?;
    let nsects_usize = usize::try_from(nsects).map_err(|_| MachoError::SizeOverflow)?;
    let expected_size = SEGMENT_CMD_SIZE
        .checked_add(
            nsects_usize
                .checked_mul(SECTION_SIZE)
                .ok_or(MachoError::SizeOverflow)?,
        )
        .ok_or(MachoError::SizeOverflow)?;
    if cmd_bytes.len() < expected_size {
        return Err(MachoError::InvalidLoadCommand);
    }
    let mut min_sect: Option<usize> = None;
    for s_idx in 0..nsects_usize {
        let soff = SEGMENT_CMD_SIZE
            .checked_add(
                s_idx
                    .checked_mul(SECTION_SIZE)
                    .ok_or(MachoError::SizeOverflow)?,
            )
            .ok_or(MachoError::SizeOverflow)?;
        let sect_fileoff = usize::try_from(read_u32(
            cmd_bytes,
            soff.checked_add(48).ok_or(MachoError::SizeOverflow)?,
        )?)
        .map_err(|_| MachoError::SizeOverflow)?;
        if sect_fileoff > 0 {
            min_sect = Some(min_sect.map_or(sect_fileoff, |current| current.min(sect_fileoff)));
        }
    }
    Ok((
        segname,
        SegmentInfo {
            cmd_index,
            vmaddr,
            vmsize,
            fileoff,
            filesize,
            nsects,
        },
        min_sect,
    ))
}

fn encode_kipferl_segment(
    vmaddr: u64,
    vmsize: u64,
    fileoff: u64,
    filesize: u64,
    payload_size: u64,
) -> Result<[u8; SEGMENT_WITH_ONE_SECTION_SIZE], MachoError> {
    let mut bytes = [0_u8; SEGMENT_WITH_ONE_SECTION_SIZE];
    write_u32(&mut bytes, 0, LC_SEGMENT_64)?;
    write_u32(
        &mut bytes,
        4,
        u32::try_from(SEGMENT_WITH_ONE_SECTION_SIZE).map_err(|_| MachoError::SizeOverflow)?,
    )?;
    write_fixed_name(&mut bytes, 8, V2_MACHO_SEGMENT)?;
    write_u64(&mut bytes, 24, vmaddr)?;
    write_u64(&mut bytes, 32, vmsize)?;
    write_u64(&mut bytes, 40, fileoff)?;
    write_u64(&mut bytes, 48, filesize)?;
    write_u32(&mut bytes, 56, VM_PROT_READ)?;
    write_u32(&mut bytes, 60, VM_PROT_READ)?;
    write_u32(&mut bytes, 64, 1)?;
    write_u32(&mut bytes, 68, 0)?;

    write_fixed_name(&mut bytes, 72, V2_MACHO_SECTION)?;
    write_fixed_name(&mut bytes, 88, V2_MACHO_SEGMENT)?;
    write_u64(&mut bytes, 104, vmaddr)?;
    write_u64(&mut bytes, 112, payload_size)?;
    write_u32(
        &mut bytes,
        120,
        u32::try_from(fileoff).map_err(|_| MachoError::SizeOverflow)?,
    )?;
    write_u32(&mut bytes, 124, 4)?;
    Ok(bytes)
}

fn shift_linkedit_references(
    cmd: u32,
    bytes: &mut [u8],
    range_start: u64,
    range_len: u64,
    delta: i128,
) -> Result<(), MachoError> {
    if delta == 0 {
        return Ok(());
    }
    let offsets: &[usize] = match cmd {
        LC_SYMTAB => &[8, 16],
        LC_DYSYMTAB => &[32, 40, 48, 56, 64, 72],
        LC_DYLD_INFO | LC_DYLD_INFO_ONLY => &[8, 16, 24, 32, 40],
        LC_FUNCTION_STARTS
        | LC_DATA_IN_CODE
        | LC_DYLIB_CODE_SIGN_DRS
        | LC_LINKER_OPTIMIZATION_HINT
        | LC_DYLD_EXPORTS_TRIE
        | LC_DYLD_CHAINED_FIXUPS
        | LC_ATOM_INFO
        | LC_FUNCTION_VARIANTS
        | LC_FUNCTION_VARIANT_FIXUPS => &[8],
        _ => &[],
    };
    let range_end = range_start
        .checked_add(range_len)
        .ok_or(MachoError::SizeOverflow)?;
    for &field_offset in offsets {
        if field_offset
            .checked_add(4)
            .ok_or(MachoError::SizeOverflow)?
            > bytes.len()
        {
            return Err(MachoError::InvalidLoadCommand);
        }
        let value = u64::from(read_u32(bytes, field_offset)?);
        if value >= range_start && value <= range_end && value != 0 {
            let shifted = i128::from(value)
                .checked_add(delta)
                .ok_or(MachoError::SizeOverflow)?;
            let shifted = u32::try_from(shifted).map_err(|_| MachoError::SizeOverflow)?;
            write_u32(bytes, field_offset, shifted)?;
        }
    }
    Ok(())
}

fn sanitized_identifier(identifier: &str) -> Vec<u8> {
    let mut out: Vec<u8> = identifier
        .bytes()
        .filter(u8::is_ascii_graphic)
        .take(64)
        .collect();
    if out.is_empty() {
        out.extend_from_slice(b"kipferl-app");
    }
    out.push(0);
    out
}

fn align_up(value: u64, alignment: u64) -> Result<u64, MachoError> {
    let rem = value
        .checked_rem(alignment)
        .ok_or(MachoError::SizeOverflow)?;
    if rem == 0 {
        Ok(value)
    } else {
        value
            .checked_add(alignment.checked_sub(rem).ok_or(MachoError::SizeOverflow)?)
            .ok_or(MachoError::SizeOverflow)
    }
}

fn slice_range(bytes: &[u8], offset: usize, length: usize) -> Result<&[u8], MachoError> {
    let end = offset.checked_add(length).ok_or(MachoError::SizeOverflow)?;
    bytes.get(offset..end).ok_or(MachoError::Truncated)
}

fn fixed_cstr(bytes: &[u8], offset: usize) -> Result<&str, MachoError> {
    let field = slice_range(bytes, offset, 16)?;
    let end = field
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(field.len());
    let trimmed = field.get(..end).ok_or(MachoError::Truncated)?;
    core::str::from_utf8(trimmed).map_err(|_| MachoError::InvalidLoadCommand)
}

fn write_fixed_name(bytes: &mut [u8], offset: usize, name: &str) -> Result<(), MachoError> {
    let src = name.as_bytes();
    if src.len() > 16 {
        return Err(MachoError::InvalidLoadCommand);
    }
    let end = offset.checked_add(16).ok_or(MachoError::SizeOverflow)?;
    let dest = bytes.get_mut(offset..end).ok_or(MachoError::Truncated)?;
    dest.fill(0);
    let prefix = dest.get_mut(..src.len()).ok_or(MachoError::Truncated)?;
    prefix.copy_from_slice(src);
    Ok(())
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, MachoError> {
    let raw: [u8; 4] = slice_range(bytes, offset, 4)?
        .try_into()
        .map_err(|_| MachoError::Truncated)?;
    Ok(u32::from_le_bytes(raw))
}

fn read_u32_be(bytes: &[u8], offset: usize) -> Result<u32, MachoError> {
    let raw: [u8; 4] = slice_range(bytes, offset, 4)?
        .try_into()
        .map_err(|_| MachoError::Truncated)?;
    Ok(u32::from_be_bytes(raw))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, MachoError> {
    let raw: [u8; 8] = slice_range(bytes, offset, 8)?
        .try_into()
        .map_err(|_| MachoError::Truncated)?;
    Ok(u64::from_le_bytes(raw))
}

fn write_u32(bytes: &mut [u8], offset: usize, value: u32) -> Result<(), MachoError> {
    let end = offset.checked_add(4).ok_or(MachoError::SizeOverflow)?;
    let dest = bytes.get_mut(offset..end).ok_or(MachoError::Truncated)?;
    dest.copy_from_slice(&value.to_le_bytes());
    Ok(())
}

fn write_u64(bytes: &mut [u8], offset: usize, value: u64) -> Result<(), MachoError> {
    let end = offset.checked_add(8).ok_or(MachoError::SizeOverflow)?;
    let dest = bytes.get_mut(offset..end).ok_or(MachoError::Truncated)?;
    dest.copy_from_slice(&value.to_le_bytes());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{MH_EXECUTE, MH_MAGIC_64, MachoError, inspect};

    #[test]
    fn rejects_excessive_ncmds_without_large_allocation() {
        let mut header = [0_u8; 64];
        header[0..4].copy_from_slice(&MH_MAGIC_64.to_le_bytes());
        header[12..16].copy_from_slice(&MH_EXECUTE.to_le_bytes());
        header[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        header[20..24].copy_from_slice(&16_u32.to_le_bytes());
        assert_eq!(inspect(&header), Err(MachoError::InvalidLoadCommand));
    }
}
