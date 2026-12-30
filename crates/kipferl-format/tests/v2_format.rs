use std::error::Error;

use kipferl_format::{
    V2_MACHO_PLACEHOLDER, V2_MACHO_SECTION, V2_MACHO_SEGMENT, V2_PAYLOAD_MAGIC, V2_TRAILER_MAGIC,
    V2_TRAILER_SIZE, V2AssetFile, V2Module, V2Payload, V2PayloadError, V2Trailer, V2TrailerError,
    crc32_ieee, elf64_image_end, macho,
};

fn simple_sha256_stub(chunk: &[u8]) -> [u8; 32] {
    let mut out = [0_u8; 32];
    for (index, slot) in out.chunks_exact_mut(4).enumerate() {
        let mut salted = Vec::with_capacity(chunk.len().saturating_add(1));
        salted.push(u8::try_from(index).unwrap_or(0));
        salted.extend_from_slice(chunk);
        slot.copy_from_slice(&crc32_ieee(&salted).to_le_bytes());
    }
    out
}

fn ensure(condition: bool, message: &str) -> Result<(), Box<dyn Error>> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

fn put_bytes(buf: &mut [u8], offset: usize, data: &[u8]) -> Result<(), Box<dyn Error>> {
    let end = offset.checked_add(data.len()).ok_or("offset overflow")?;
    buf.get_mut(offset..end)
        .ok_or("slice out of bounds")?
        .copy_from_slice(data);
    Ok(())
}

fn put_u16(buf: &mut [u8], offset: usize, value: u16) -> Result<(), Box<dyn Error>> {
    put_bytes(buf, offset, &value.to_le_bytes())
}

fn put_u32(buf: &mut [u8], offset: usize, value: u32) -> Result<(), Box<dyn Error>> {
    put_bytes(buf, offset, &value.to_le_bytes())
}

fn put_u64(buf: &mut [u8], offset: usize, value: u64) -> Result<(), Box<dyn Error>> {
    put_bytes(buf, offset, &value.to_le_bytes())
}

#[test]
fn v2_trailer_round_trips_and_validates_layout() {
    let trailer = V2Trailer {
        payload_offset: 1_000_000,
        payload_size: 256,
    };
    let encoded = trailer.encode();
    assert_eq!(encoded.len(), V2_TRAILER_SIZE);
    assert_eq!(V2Trailer::decode(&encoded), Ok(trailer));
    assert!(trailer.validate_layout(1_000_288).is_ok());
    assert_eq!(
        trailer.validate_layout(1_000_287),
        Err(V2TrailerError::LayoutMismatch)
    );
    assert_eq!(
        V2Trailer {
            payload_offset: 0,
            payload_size: 10
        }
        .validate_layout(42),
        Err(V2TrailerError::PayloadStartsAtZero)
    );
    assert_eq!(
        V2Trailer {
            payload_offset: 100,
            payload_size: 0
        }
        .validate_layout(132),
        Err(V2TrailerError::EmptyPayload)
    );
}

#[test]
fn v2_payload_round_trips_marker_bytes_modules_assets_and_large_scripts()
-> Result<(), Box<dyn Error>> {
    let large_script = format!(
        "# markers inside source: {} {} MCHARM01\n{}\nprint('ok')\n",
        core::str::from_utf8(&V2_TRAILER_MAGIC)?,
        core::str::from_utf8(&V2_PAYLOAD_MAGIC)?,
        "x = 1\n".repeat(40_000),
    );
    let payload = V2Payload {
        entry_filename: "src/app.py".to_owned(),
        entry_source: large_script,
        modules: vec![
            V2Module {
                name: "pkg".to_owned(),
                filename: "src/pkg/__init__.py".to_owned(),
                is_package: true,
                source: "VALUE = 1\n".to_owned(),
            },
            V2Module {
                name: "pkg.sub".to_owned(),
                filename: "src/pkg/sub.py".to_owned(),
                is_package: false,
                source: "DATA = b'KPFRL002KPFRLP02'\n".to_owned(),
            },
        ],
        asset_directories: vec!["assets/empty".to_owned()],
        asset_files: vec![
            V2AssetFile {
                path: "assets/data.bin".to_owned(),
                data: vec![0, 1, 2, 255, b'K', b'P'],
                executable: false,
            },
            V2AssetFile {
                path: "assets/tool.sh".to_owned(),
                data: b"#!/bin/sh\necho ok\n".to_vec(),
                executable: true,
            },
        ],
        bytecode: Some(kipferl_format::V2Bytecode {
            runtime_fingerprint: [0x42; 32],
            entry: vec![0x4f, 0x43, 1, 3, 9, 8, 7],
            modules: vec![vec![1, 2, 3], Vec::new()],
        }),
    };
    let encoded = payload.encode()?;
    let decoded = V2Payload::decode(&encoded)?;
    ensure(decoded == payload, "decoded payload mismatch")?;
    ensure(decoded.has_assets(), "expected assets")?;

    let mut fake_runtime = vec![0_u8; 64];
    // Spurious magic followed by arbitrary bytes must be ignored.
    fake_runtime.extend_from_slice(&kipferl_format::BYTECODE_FINGERPRINT_MAGIC);
    fake_runtime.extend_from_slice(&[0xaa; 36]);
    // Valid CRC-framed record.
    let mut record = [0_u8; 40];
    record[..8].copy_from_slice(&kipferl_format::BYTECODE_FINGERPRINT_MAGIC);
    record[8..40].copy_from_slice(&[0x42; 32]);
    fake_runtime.extend_from_slice(&record);
    fake_runtime.extend_from_slice(&crc32_ieee(&record).to_le_bytes());
    fake_runtime.extend_from_slice(&[0_u8; 64]);
    ensure(
        kipferl_format::find_runtime_bytecode_fingerprint(&fake_runtime) == Some([0x42; 32]),
        "runtime bytecode fingerprint scan mismatch",
    )?;
    Ok(())
}

#[test]
fn v2_payload_rejects_corruption_and_truncation() -> Result<(), Box<dyn Error>> {
    let payload = V2Payload {
        entry_filename: "hi.py".to_owned(),
        entry_source: "print('hi')\n".to_owned(),
        modules: Vec::new(),
        asset_directories: Vec::new(),
        asset_files: Vec::new(),
        bytecode: None,
    };
    let encoded = payload.encode()?;

    let mut flipped = encoded.clone();
    if let Some(last) = flipped.last_mut() {
        *last ^= 0x01;
    }
    ensure(
        V2Payload::decode(&flipped) == Err(V2PayloadError::ChecksumMismatch),
        "bit flip must fail CRC",
    )?;

    let truncated = encoded
        .get(..encoded.len().saturating_sub(1))
        .ok_or("slice")?;
    ensure(
        V2Payload::decode(truncated) == Err(V2PayloadError::ChecksumMismatch),
        "truncation must fail CRC",
    )?;
    ensure(
        V2Payload::decode(encoded.get(..10).ok_or("slice")?) == Err(V2PayloadError::TooShort),
        "short buffer must fail TooShort",
    )?;

    let mut bad_magic = encoded.clone();
    put_bytes(&mut bad_magic, 0, b"X")?;
    ensure(
        V2Payload::decode(&bad_magic) == Err(V2PayloadError::InvalidMagic),
        "bad magic must fail InvalidMagic",
    )?;

    let mut trailing = encoded;
    trailing.push(0);
    ensure(
        V2Payload::decode(&trailing) == Err(V2PayloadError::ChecksumMismatch),
        "trailing byte must fail CRC",
    )?;
    Ok(())
}

#[test]
fn crc32_matches_standard_check_vector() {
    assert_eq!(crc32_ieee(b"123456789"), 0xcbf4_3926);
}

#[test]
fn elf64_image_end_detects_appended_payload_bounds() -> Result<(), Box<dyn Error>> {
    let mut elf = vec![0_u8; 256];
    put_bytes(&mut elf, 0, b"\x7fELF")?;
    put_bytes(&mut elf, 4, &[2, 1])?;
    put_u64(&mut elf, 40, 128)?;
    put_u16(&mut elf, 58, 64)?;
    put_u16(&mut elf, 60, 2)?;
    ensure(elf64_image_end(&elf) == Some(256), "expected end at 256")?;
    Ok(())
}

fn build_kipferl_placeholder_cmd(
    text_file_size: usize,
    kipferl_file_size: usize,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut kip = vec![0_u8; 152];
    let vm = 0x1_0000_0000_u64.saturating_add(u64::try_from(text_file_size)?);
    put_u32(&mut kip, 0, 0x19)?;
    put_u32(&mut kip, 4, 152)?;
    put_bytes(&mut kip, 8, V2_MACHO_SEGMENT.as_bytes())?;
    put_u64(&mut kip, 24, vm)?;
    put_u64(&mut kip, 32, u64::try_from(kipferl_file_size)?)?;
    put_u64(&mut kip, 40, u64::try_from(text_file_size)?)?;
    put_u64(&mut kip, 48, u64::try_from(kipferl_file_size)?)?;
    put_u32(&mut kip, 56, 1)?;
    put_u32(&mut kip, 60, 1)?;
    put_u32(&mut kip, 64, 1)?;
    put_bytes(&mut kip, 72, V2_MACHO_SECTION.as_bytes())?;
    put_bytes(&mut kip, 88, V2_MACHO_SEGMENT.as_bytes())?;
    put_u64(&mut kip, 104, vm)?;
    put_u64(&mut kip, 112, u64::try_from(V2_MACHO_PLACEHOLDER.len())?)?;
    put_u32(&mut kip, 120, u32::try_from(text_file_size)?)?;
    Ok(kip)
}

fn synthetic_macho(
    cputype: u32,
    with_kipferl: bool,
    with_codesig: bool,
    header_pad: usize,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let page_size: usize = if cputype == 0x0100_000c {
        0x4000
    } else {
        0x1000
    };
    let text_file_size = page_size;
    let kipferl_file_size = if with_kipferl { page_size } else { 0 };
    let linkedit_fileoff = text_file_size.saturating_add(kipferl_file_size);
    let linkedit_body = vec![0xaa_u8; 128];
    let old_sig_len: usize = if with_codesig { 64 } else { 0 };
    let linkedit_filesize = linkedit_body.len().saturating_add(old_sig_len);

    let mut cmds = Vec::new();
    let mut ncmds = 0_u32;

    let mut text_cmd = vec![0_u8; 152];
    put_u32(&mut text_cmd, 0, 0x19)?;
    put_u32(&mut text_cmd, 4, 152)?;
    put_bytes(&mut text_cmd, 8, b"__TEXT")?;
    put_u64(&mut text_cmd, 24, 0x1_0000_0000)?;
    put_u64(&mut text_cmd, 32, u64::try_from(text_file_size)?)?;
    put_u64(&mut text_cmd, 48, u64::try_from(text_file_size)?)?;
    put_u32(&mut text_cmd, 56, 5)?;
    put_u32(&mut text_cmd, 60, 5)?;
    put_u32(&mut text_cmd, 64, 1)?;
    put_bytes(&mut text_cmd, 72, b"__text")?;
    put_bytes(&mut text_cmd, 88, b"__TEXT")?;
    cmds.extend_from_slice(&text_cmd);
    ncmds = ncmds.saturating_add(1);

    if with_kipferl {
        cmds.extend_from_slice(&build_kipferl_placeholder_cmd(
            text_file_size,
            kipferl_file_size,
        )?);
        ncmds = ncmds.saturating_add(1);
    }

    let mut linkedit = vec![0_u8; 72];
    let linkedit_vm = 0x1_0000_0000_u64.saturating_add(u64::try_from(linkedit_fileoff)?);
    put_u32(&mut linkedit, 0, 0x19)?;
    put_u32(&mut linkedit, 4, 72)?;
    put_bytes(&mut linkedit, 8, b"__LINKEDIT")?;
    put_u64(&mut linkedit, 24, linkedit_vm)?;
    put_u64(&mut linkedit, 32, u64::try_from(page_size)?)?;
    put_u64(&mut linkedit, 40, u64::try_from(linkedit_fileoff)?)?;
    put_u64(&mut linkedit, 48, u64::try_from(linkedit_filesize)?)?;
    put_u32(&mut linkedit, 56, 1)?;
    put_u32(&mut linkedit, 60, 1)?;
    cmds.extend_from_slice(&linkedit);
    ncmds = ncmds.saturating_add(1);

    let mut symtab = vec![0_u8; 24];
    put_u32(&mut symtab, 0, 0x2)?;
    put_u32(&mut symtab, 4, 24)?;
    put_u32(&mut symtab, 8, u32::try_from(linkedit_fileoff)?)?;
    put_u32(
        &mut symtab,
        16,
        u32::try_from(linkedit_fileoff.saturating_add(64))?,
    )?;
    cmds.extend_from_slice(&symtab);
    ncmds = ncmds.saturating_add(1);

    if with_codesig {
        let mut sig = vec![0_u8; 16];
        put_u32(&mut sig, 0, 0x1d)?;
        put_u32(&mut sig, 4, 16)?;
        put_u32(
            &mut sig,
            8,
            u32::try_from(linkedit_fileoff.saturating_add(linkedit_body.len()))?,
        )?;
        put_u32(&mut sig, 12, u32::try_from(old_sig_len)?)?;
        cmds.extend_from_slice(&sig);
        ncmds = ncmds.saturating_add(1);
    }

    let first_sect_off = 32_usize
        .saturating_add(cmds.len())
        .saturating_add(header_pad);
    let text_addr = 0x1_0000_0000_u64.saturating_add(u64::try_from(first_sect_off)?);
    put_u64(&mut cmds, 104, text_addr)?;
    put_u64(
        &mut cmds,
        112,
        u64::try_from(text_file_size.saturating_sub(first_sect_off))?,
    )?;
    put_u32(&mut cmds, 120, u32::try_from(first_sect_off)?)?;

    let mut image = vec![0_u8; linkedit_fileoff.saturating_add(linkedit_filesize)];
    put_u32(&mut image, 0, 0xfeed_facf)?;
    put_u32(&mut image, 4, cputype)?;
    put_u32(&mut image, 12, 2)?;
    put_u32(&mut image, 16, ncmds)?;
    put_u32(&mut image, 20, u32::try_from(cmds.len())?)?;
    put_bytes(&mut image, 32, &cmds)?;
    if with_kipferl {
        put_bytes(&mut image, text_file_size, &V2_MACHO_PLACEHOLDER)?;
    }
    put_bytes(&mut image, linkedit_fileoff, &linkedit_body)?;
    Ok(image)
}

#[test]
fn macho_injects_and_signs_arm64_and_x86_64_both_paths() -> Result<(), Box<dyn Error>> {
    let payload = V2Payload {
        entry_filename: "hi.py".to_owned(),
        entry_source: "print('hello macos')\n".to_owned(),
        modules: Vec::new(),
        asset_directories: Vec::new(),
        asset_files: Vec::new(),
        bytecode: None,
    }
    .encode()?;

    for (cputype, with_kipferl, with_codesig, pad) in [
        (0x0100_000c, true, true, 0),
        (0x0100_000c, false, true, 256),
        (0x0100_0007, true, false, 32),
        (0x0100_0007, false, false, 256),
    ] {
        let input = synthetic_macho(cputype, with_kipferl, with_codesig, pad)?;
        let signed = macho::inject_and_sign(&input, &payload, "hi-app", simple_sha256_stub)?;
        let extracted = macho::read_section(&signed, V2_MACHO_SEGMENT, V2_MACHO_SECTION)?
            .ok_or("payload section missing")?;
        ensure(extracted == payload.as_slice(), "section payload mismatch")?;
        macho::verify_ad_hoc_signature(&signed, simple_sha256_stub)?;
        let layout = macho::inspect(&signed)?;
        ensure(layout.has_kipferl_segment, "missing __KIPFERL segment")?;
        ensure(layout.has_code_signature, "missing LC_CODE_SIGNATURE")?;
        let page = if cputype == 0x0100_000c {
            0x4000
        } else {
            0x1000
        };
        ensure(
            layout.linkedit_vmsize.checked_rem(page) == Some(0),
            "__LINKEDIT vmsize must be page-aligned",
        )?;
    }
    Ok(())
}

#[test]
fn macho_refuses_to_overwrite_text_when_header_padding_is_too_small() -> Result<(), Box<dyn Error>>
{
    let input = synthetic_macho(0x0100_000c, false, true, 48)?;
    let error = macho::inject_and_sign(&input, b"payload", "app", simple_sha256_stub)
        .err()
        .ok_or("expected insufficient padding error")?;
    ensure(
        error
            == macho::MachoError::InsufficientHeaderPadding {
                available: 48,
                needed: 152,
            },
        "unexpected error variant",
    )?;
    Ok(())
}
