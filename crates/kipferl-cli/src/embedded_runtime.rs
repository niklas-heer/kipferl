use std::io::{self, Read};
use std::sync::OnceLock;

use flate2::read::GzDecoder;

const FULL_RUNTIME_GZIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/full-runtime.gz"));
const CORE_RUNTIME_PATCH_GZIP: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/core-runtime.patch.gz"));

const DELTA_MAGIC: &[u8; 8] = b"KPFRLD1\0";
const DELTA_MODE_RAW: u8 = 0;
const DELTA_MODE_COPY: u8 = 1;
const DELTA_MODE_DIFF: u8 = 2;
const MAX_RUNTIME_BYTES: usize = 32 * 1024 * 1024;

include!(concat!(env!("OUT_DIR"), "/embedded_runtime_keys.rs"));

static FULL_RUNTIME: OnceLock<io::Result<Vec<u8>>> = OnceLock::new();
static CORE_RUNTIME: OnceLock<io::Result<Vec<u8>>> = OnceLock::new();

pub fn full() -> io::Result<&'static [u8]> {
    FULL_RUNTIME
        .get_or_init(|| decompress(FULL_RUNTIME_GZIP, "full"))
        .as_deref()
        .map_err(|error| io::Error::new(error.kind(), error.to_string()))
}

pub fn core() -> io::Result<&'static [u8]> {
    let base = full()?;
    CORE_RUNTIME
        .get_or_init(|| {
            let patch = decompress(CORE_RUNTIME_PATCH_GZIP, "core")?;
            apply_core_patch(base, &patch)
        })
        .as_deref()
        .map_err(|error| io::Error::new(error.kind(), error.to_string()))
}

pub const fn full_key() -> u64 {
    EMBEDDED_FULL_RUNTIME_KEY
}

#[cfg(test)]
pub const fn core_key() -> u64 {
    EMBEDDED_CORE_RUNTIME_KEY
}

fn decompress(compressed: &[u8], profile: &str) -> io::Result<Vec<u8>> {
    let mut runtime = Vec::new();
    let limit = u64::try_from(MAX_RUNTIME_BYTES).unwrap_or(u64::MAX);
    GzDecoder::new(compressed)
        .take(limit.saturating_add(1))
        .read_to_end(&mut runtime)
        .map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("embedded {profile} runtime is corrupt: {error}"),
            )
        })?;
    if runtime.len() > MAX_RUNTIME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("embedded {profile} runtime is corrupt: exceeds size limit"),
        ));
    }
    Ok(runtime)
}

fn corrupt_core(detail: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("embedded core runtime is corrupt: {detail}"),
    )
}

fn read_u32_le(slice: &[u8], offset: usize) -> io::Result<usize> {
    let bytes: [u8; 4] = slice
        .get(offset..offset.saturating_add(4))
        .and_then(|chunk| chunk.try_into().ok())
        .ok_or_else(|| corrupt_core("truncated delta header"))?;
    usize::try_from(u32::from_le_bytes(bytes))
        .map_err(|_| corrupt_core("delta field overflows usize"))
}

fn decode_varint_u64(data: &[u8], cursor: &mut usize) -> io::Result<u64> {
    let mut value = 0_u64;
    let mut shift = 0_u32;
    loop {
        let byte = *data
            .get(*cursor)
            .ok_or_else(|| corrupt_core("truncated varint"))?;
        *cursor = cursor
            .checked_add(1)
            .ok_or_else(|| corrupt_core("cursor overflow"))?;
        if shift >= 64 || (shift == 63 && byte > 1) {
            return Err(corrupt_core("varint overflow"));
        }
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
        shift = shift.saturating_add(7);
    }
}

fn decode_zigzag_i64(data: &[u8], cursor: &mut usize) -> io::Result<i64> {
    let raw = decode_varint_u64(data, cursor)?;
    let half = i64::try_from(raw >> 1).map_err(|_| corrupt_core("zigzag overflow"))?;
    if raw & 1 == 0 {
        Ok(half)
    } else {
        Ok(!half)
    }
}

struct ParsedDelta<'a> {
    has_diffs: bool,
    target_len: usize,
    copy_count: usize,
    kinds: &'a [u8],
    lengths: Vec<usize>,
    copy_deltas: Vec<i64>,
    lits: &'a [u8],
    diffs: &'a [u8],
}

fn parse_delta_sections(patch: &[u8], has_diffs: bool) -> io::Result<ParsedDelta<'_>> {
    let header_start = DELTA_MAGIC.len().saturating_add(1);
    let target_len = read_u32_le(patch, header_start)?;
    let op_count = read_u32_le(patch, header_start.saturating_add(4))?;
    let copy_count = read_u32_le(patch, header_start.saturating_add(8))?;
    let lits_len = read_u32_le(patch, header_start.saturating_add(12))?;
    if target_len > MAX_RUNTIME_BYTES {
        return Err(corrupt_core("target length exceeds limit"));
    }

    let mut cursor = header_start.saturating_add(16);
    let kinds_end = cursor
        .checked_add(op_count)
        .ok_or_else(|| corrupt_core("op count overflow"))?;
    let kinds = patch
        .get(cursor..kinds_end)
        .ok_or_else(|| corrupt_core("truncated op kinds"))?;
    cursor = kinds_end;

    let mut lengths = Vec::with_capacity(op_count.min(1_048_576));
    for _ in 0..op_count {
        let len_u64 = decode_varint_u64(patch, &mut cursor)?;
        let len = usize::try_from(len_u64).map_err(|_| corrupt_core("op length overflow"))?;
        lengths.push(len);
    }

    let mut copy_deltas = Vec::with_capacity(copy_count.min(1_048_576));
    for _ in 0..copy_count {
        copy_deltas.push(decode_zigzag_i64(patch, &mut cursor)?);
    }

    let lits_end = cursor
        .checked_add(lits_len)
        .ok_or_else(|| corrupt_core("literal length overflow"))?;
    let lits = patch
        .get(cursor..lits_end)
        .ok_or_else(|| corrupt_core("truncated literals"))?;
    let diffs = patch.get(lits_end..).unwrap_or_default();
    if !has_diffs && !diffs.is_empty() {
        return Err(corrupt_core("trailing delta bytes"));
    }

    Ok(ParsedDelta {
        has_diffs,
        target_len,
        copy_count,
        kinds,
        lengths,
        copy_deltas,
        lits,
        diffs,
    })
}

fn apply_core_patch(base: &[u8], patch: &[u8]) -> io::Result<Vec<u8>> {
    if patch.get(..DELTA_MAGIC.len()) != Some(DELTA_MAGIC.as_slice()) {
        return Err(corrupt_core("missing delta magic"));
    }
    let mode = *patch
        .get(DELTA_MAGIC.len())
        .ok_or_else(|| corrupt_core("missing delta mode"))?;
    if mode == DELTA_MODE_RAW {
        return Ok(patch
            .get(DELTA_MAGIC.len().saturating_add(1)..)
            .unwrap_or_default()
            .to_vec());
    }
    if mode != DELTA_MODE_COPY && mode != DELTA_MODE_DIFF {
        return Err(corrupt_core("unsupported delta mode"));
    }
    let parsed = parse_delta_sections(patch, mode == DELTA_MODE_DIFF)?;

    let mut output = Vec::with_capacity(parsed.target_len);
    let mut lit_cursor = 0_usize;
    let mut diff_cursor = 0_usize;
    let mut copy_cursor = 0_usize;
    let mut prev_end = 0_i64;
    for (&kind, &len) in parsed.kinds.iter().zip(&parsed.lengths) {
        match kind {
            0 => {
                let end = lit_cursor
                    .checked_add(len)
                    .ok_or_else(|| corrupt_core("literal cursor overflow"))?;
                let chunk = parsed
                    .lits
                    .get(lit_cursor..end)
                    .ok_or_else(|| corrupt_core("literal slice out of bounds"))?;
                output.extend_from_slice(chunk);
                lit_cursor = end;
            }
            1 => {
                let delta = *parsed
                    .copy_deltas
                    .get(copy_cursor)
                    .ok_or_else(|| corrupt_core("copy count underflow"))?;
                copy_cursor = copy_cursor.saturating_add(1);
                let start_i64 = prev_end
                    .checked_add(delta)
                    .ok_or_else(|| corrupt_core("copy offset overflow"))?;
                let start =
                    usize::try_from(start_i64).map_err(|_| corrupt_core("negative copy offset"))?;
                let end = start
                    .checked_add(len)
                    .ok_or_else(|| corrupt_core("copy end overflow"))?;
                let chunk = base
                    .get(start..end)
                    .ok_or_else(|| corrupt_core("copy slice out of bounds"))?;
                if parsed.has_diffs {
                    let d_end = diff_cursor
                        .checked_add(len)
                        .ok_or_else(|| corrupt_core("diff cursor overflow"))?;
                    let d_chunk = parsed
                        .diffs
                        .get(diff_cursor..d_end)
                        .ok_or_else(|| corrupt_core("diff slice out of bounds"))?;
                    for (&bb, &db) in chunk.iter().zip(d_chunk) {
                        output.push(bb.wrapping_add(db));
                    }
                    diff_cursor = d_end;
                } else {
                    output.extend_from_slice(chunk);
                }
                prev_end =
                    i64::try_from(end).map_err(|_| corrupt_core("copy end exceeds i64"))?;
            }
            _ => return Err(corrupt_core("unknown op kind")),
        }
    }

    if copy_cursor != parsed.copy_count
        || lit_cursor != parsed.lits.len()
        || (parsed.has_diffs && diff_cursor != parsed.diffs.len())
        || output.len() != parsed.target_len
    {
        return Err(corrupt_core("reconstructed size mismatch"));
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::{apply_core_patch, core, core_key, decompress, full, full_key};
    use crate::run_command::stable_hash;

    #[test]
    fn corrupt_runtime_has_actionable_error() {
        let error = decompress(b"not gzip", "core").expect_err("corrupt asset");
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert!(
            error
                .to_string()
                .contains("embedded core runtime is corrupt")
        );
    }

    #[test]
    fn corrupt_core_delta_fails_closed() {
        let error = apply_core_patch(b"base bytes", b"bad magic").expect_err("corrupt delta");
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert!(
            error
                .to_string()
                .contains("embedded core runtime is corrupt")
        );
    }

    #[test]
    fn embedded_runtime_keys_match_decompressed_content() {
        assert_eq!(stable_hash(full().expect("full runtime")), full_key());
        assert_eq!(stable_hash(core().expect("core runtime")), core_key());
        assert!(core().expect("core runtime").len() < full().expect("full runtime").len());
    }
}
