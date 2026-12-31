#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::exit,
    clippy::panic_in_result_fn
)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use flate2::{Compression, GzBuilder};
use serde_json::Value;

#[path = "../../.cargo/release-link.rs"]
mod release_link;

const DELTA_MAGIC: &[u8; 8] = b"KPFRLD1\0";
const DELTA_MODE_RAW: u8 = 0;
const DELTA_MODE_COPY: u8 = 1;
const DELTA_MODE_DIFF: u8 = 2;
const DELTA_WINDOW: usize = 12;
const DELTA_STRIDE: usize = 4;
const DELTA_MAX_BRIDGE_GAP: usize = 12;
const DELTA_BRIDGE_MATCH: usize = 5;
const DELTA_MAX_CANDIDATES: usize = 4;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    release_link::configure_release_binary_linking();
    let operating_system = env::var("CARGO_CFG_TARGET_OS")?;
    let architecture = env::var("CARGO_CFG_TARGET_ARCH")?;
    let suffix = match (operating_system.as_str(), architecture.as_str()) {
        ("macos", "aarch64") => "macos-aarch64",
        ("macos", "x86_64") => "macos-x86_64",
        ("linux", "aarch64") => "linux-aarch64",
        ("linux", "x86_64") => "linux-x86_64",
        unsupported => return Err(format!("unsupported Kipferl host: {unsupported:?}").into()),
    };
    let assets = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join("assets");
    let full = assets.join(format!("pocketpy-kipferl-{suffix}"));
    let core = assets.join(format!("pocketpy-kipferl-core-{suffix}"));
    println!("cargo:rerun-if-changed={}", full.display());
    println!("cargo:rerun-if-changed={}", core.display());

    let full_content = read_asset(&full)?;
    let core_content = read_asset(&core)?;
    let output_directory =
        PathBuf::from(env::var_os("OUT_DIR").ok_or("Cargo must supply OUT_DIR")?);
    compress(&full_content, &output_directory.join("full-runtime.gz"))?;
    write_core_patch(
        &full_content,
        &core_content,
        &output_directory.join("core-runtime.patch.gz"),
    )?;
    let evidence = assets.join("../../../compatibility/packages");
    for name in ["catalog", "popularity-catalog", "popularity-audit"] {
        let source = evidence.join(format!("{name}.json"));
        println!("cargo:rerun-if-changed={}", source.display());
        let content = fs::read(&source)?;
        if content.len() > 8 * 1024 * 1024 {
            return Err(format!("embedded evidence {} exceeds 8 MiB", source.display()).into());
        }
        compress(&content, &output_directory.join(format!("{name}.json.gz")))?;
    }
    let conformance = assets.join("../../../conformance");
    compress(
        &conformance_status(&conformance)?,
        &output_directory.join("conformance-status.json.gz"),
    )?;
    fs::write(
        output_directory.join("cpython_modules.rs"),
        cpython_modules(&conformance)?,
    )?;
    fs::write(
        output_directory.join("embedded_runtime_keys.rs"),
        format!(
            "const EMBEDDED_FULL_RUNTIME_KEY: u64 = {};\n#[cfg(test)]\nconst EMBEDDED_CORE_RUNTIME_KEY: u64 = {};\n",
            rust_hex(stable_hash(&full_content)),
            rust_hex(stable_hash(&core_content))
        ),
    )?;
    Ok(())
}

/// What `kipferl check` reads of the files that the conformance suite generates,
/// as one document. The rest of `status.json` is evidence for people and would
/// make the CLI larger. A checkout without the files gives a CLI whose `check`
/// command says that it has no data.
fn conformance_status(directory: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let status = directory.join("status.json");
    let surface = directory.join("surface/cpython-3.12-linux.json");
    println!("cargo:rerun-if-changed={}", status.display());
    println!("cargo:rerun-if-changed={}", surface.display());
    let content = match fs::read(&status) {
        Ok(content) => content,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut status: Value = serde_json::from_slice(&content)?;
    let surface: Value = serde_json::from_slice(&fs::read(&surface)?)?;
    let symbols = status
        .get_mut("symbols")
        .and_then(Value::as_object_mut)
        .ok_or("conformance/status.json has no symbols")?;
    for (name, symbol) in symbols {
        let kind = surface.get(name).and_then(|entry| entry.get("kind"));
        if let Some(symbol) = symbol.as_object_mut() {
            // Of these, the check asks whether any case passes.
            let status = symbol.get("status").and_then(Value::as_str);
            let is_unclear = matches!(status, Some("unknown" | "missing"));
            symbol.retain(|field, _| {
                ["kind", "status", "reasons", "failing", "compared"].contains(&field.as_str())
                    || field == "passing" && is_unclear
            });
            if let Some(kind) = kind {
                symbol.insert("kind".to_owned(), kind.clone());
            }
        }
    }
    keep_known_failures(&mut status)?;
    Ok(serde_json::to_vec(&status)?)
}

/// Drop the cases that pass, the behaviours they prove, and every section that
/// `Document` in `check/support.rs` does not name.
fn keep_known_failures(status: &mut Value) -> Result<(), Box<dyn std::error::Error>> {
    let status = status
        .as_object_mut()
        .ok_or("conformance/status.json is not an object")?;
    status.retain(|section, _| {
        [
            "schema",
            "python",
            "symbols",
            "behaviours",
            "cases",
            "causes",
        ]
        .contains(&section.as_str())
    });
    let mut failing = BTreeSet::new();
    if let Some(cases) = status.get_mut("cases").and_then(Value::as_object_mut) {
        cases.retain(|_, case| case.get("known_failures").is_some());
        for (name, case) in cases {
            failing.insert(name.clone());
            if let Some(case) = case.as_object_mut() {
                case.retain(|field, _| ["behaviours", "known_failures"].contains(&field.as_str()));
            }
        }
    }
    if let Some(behaviours) = status.get_mut("behaviours").and_then(Value::as_object_mut) {
        behaviours.retain(|_, behaviour| {
            behaviour
                .get("case")
                .and_then(Value::as_str)
                .is_some_and(|case| failing.contains(case))
        });
        for behaviour in behaviours.values_mut().filter_map(Value::as_object_mut) {
            behaviour.retain(|field, _| field == "case");
        }
    }
    Ok(())
}

/// The modules of `CPython`, to tell them from the ones that only Kipferl has.
fn cpython_modules(directory: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let surface: BTreeMap<String, Value> =
        match fs::read(directory.join("surface/cpython-3.12-linux.json")) {
            Ok(content) => serde_json::from_slice(&content)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => return Err(error.into()),
        };
    let names: Vec<_> = surface
        .iter()
        .filter(|(_, entry)| entry.get("kind").and_then(Value::as_str) == Some("module"))
        .map(|(name, _)| name)
        .collect();
    Ok(format!("const CPYTHON_MODULES: &[&str] = &{names:?};\n"))
}

fn read_asset(path: &Path) -> io::Result<Vec<u8>> {
    fs::read(path).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("cannot read embedded runtime {}: {error}", path.display()),
        )
    })
}

fn compress_bytes(content: &[u8]) -> io::Result<Vec<u8>> {
    let mut encoder = GzBuilder::new()
        .mtime(0)
        .write(Vec::new(), Compression::best());
    encoder.write_all(content)?;
    encoder.finish()
}

fn compress(content: &[u8], output: &Path) -> io::Result<()> {
    let compressed = compress_bytes(content)?;
    fs::write(output, &compressed).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "cannot write compressed runtime {}: {error}",
                output.display()
            ),
        )
    })
}

fn write_core_patch(
    full: &[u8],
    core: &[u8],
    output: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut raw_payload = Vec::with_capacity(
        DELTA_MAGIC
            .len()
            .saturating_add(1)
            .saturating_add(core.len()),
    );
    raw_payload.extend_from_slice(DELTA_MAGIC);
    raw_payload.push(DELTA_MODE_RAW);
    raw_payload.extend_from_slice(core);
    let raw_gz = compress_bytes(&raw_payload)?;

    let delta_payload = encode_copy_delta(full, core)?;
    verify_copy_delta(full, &delta_payload, core)?;
    let delta_gz = compress_bytes(&delta_payload)?;

    let best = if delta_gz.len() < raw_gz.len() {
        &delta_gz
    } else {
        &raw_gz
    };
    fs::write(output, best)?;
    Ok(())
}

fn encode_varint_u64(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let low = u8::try_from(value & 0x7f).unwrap_or(0);
        value >>= 7;
        let byte = if value != 0 { low | 0x80 } else { low };
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn encode_zigzag_i64(out: &mut Vec<u8>, value: i64) {
    let zigzag = if value >= 0 {
        u64::try_from(value).unwrap_or(0).wrapping_shl(1)
    } else {
        u64::try_from(value.wrapping_neg().wrapping_sub(1))
            .unwrap_or(0)
            .wrapping_shl(1)
            | 1
    };
    encode_varint_u64(out, zigzag);
}

fn extend_match_bounds(
    base: &[u8],
    target: &[u8],
    cur_lit: &mut Vec<u8>,
    index_in_target: usize,
    match_pos: usize,
) -> (usize, usize, usize) {
    let mut back = 0_usize;
    while back < cur_lit.len() && back < match_pos {
        let lit_idx = cur_lit.len().saturating_sub(1).saturating_sub(back);
        let base_idx = match_pos.saturating_sub(1).saturating_sub(back);
        if cur_lit.get(lit_idx) == base.get(base_idx) {
            back = back.saturating_add(1);
        } else {
            break;
        }
    }
    if back > 0 {
        cur_lit.truncate(cur_lit.len().saturating_sub(back));
    }
    let adjusted_i = index_in_target.saturating_sub(back);
    let start = match_pos.saturating_sub(back);
    let mut mlen = DELTA_WINDOW.saturating_add(back);
    loop {
        while adjusted_i.saturating_add(mlen) < target.len()
            && start.saturating_add(mlen) < base.len()
            && target.get(adjusted_i.saturating_add(mlen)) == base.get(start.saturating_add(mlen))
        {
            mlen = mlen.saturating_add(1);
        }
        // Bridge short displacement differences (e.g. 4-byte PC-relative call/lea
        // targets inside otherwise identical functions) so one copy op covers the
        // whole function and the sparse diff stream compresses away in gzip.
        let mut bridged = false;
        for gap in 1..=DELTA_MAX_BRIDGE_GAP {
            let t_after = adjusted_i.saturating_add(mlen).saturating_add(gap);
            let b_after = start.saturating_add(mlen).saturating_add(gap);
            let t_end = t_after.saturating_add(DELTA_BRIDGE_MATCH);
            let b_end = b_after.saturating_add(DELTA_BRIDGE_MATCH);
            if let (Some(t_slice), Some(b_slice)) =
                (target.get(t_after..t_end), base.get(b_after..b_end))
                && t_slice == b_slice
            {
                mlen = mlen.saturating_add(gap).saturating_add(DELTA_BRIDGE_MATCH);
                bridged = true;
                break;
            }
        }
        if !bridged {
            break;
        }
    }
    (adjusted_i, start, mlen)
}

fn best_candidate_match(
    base: &[u8],
    target: &[u8],
    pos: usize,
    prev_end: i64,
    candidates: &[usize],
) -> Option<usize> {
    let mut best: Option<((usize, u64), usize)> = None;
    for &candidate in candidates {
        let mut match_len = DELTA_WINDOW;
        while target.get(pos.saturating_add(match_len))
            == base.get(candidate.saturating_add(match_len))
            && pos.saturating_add(match_len) < target.len()
            && candidate.saturating_add(match_len) < base.len()
        {
            match_len = match_len.saturating_add(1);
        }
        let distance = i64::try_from(candidate)
            .unwrap_or(i64::MAX)
            .abs_diff(prev_end);
        let score = (match_len, u64::MAX.saturating_sub(distance));
        if best.is_none_or(|(best_score, _)| score > best_score) {
            best = Some((score, candidate));
        }
    }
    best.map(|(_, candidate)| candidate)
}

fn encode_copy_delta(base: &[u8], target: &[u8]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut index: HashMap<&[u8], Vec<usize>> = HashMap::new();
    if let Some(limit) = base.len().checked_sub(DELTA_WINDOW) {
        let mut pos = 0_usize;
        while pos <= limit {
            if let Some(window) = base.get(pos..pos.saturating_add(DELTA_WINDOW)) {
                let entry = index.entry(window).or_default();
                if entry.len() < DELTA_MAX_CANDIDATES {
                    entry.push(pos);
                }
            }
            pos = pos.saturating_add(DELTA_STRIDE);
        }
    }

    let mut kinds = Vec::new();
    let mut lens = Vec::new();
    let mut offs = Vec::new();
    let mut lits = Vec::new();
    let mut diffs = Vec::new();
    let mut cur_lit = Vec::new();
    let mut copy_count = 0_u32;
    let mut prev_end = 0_i64;
    let mut pos = 0_usize;

    while let Some(window) = target.get(pos..pos.saturating_add(DELTA_WINDOW)) {
        if let Some(candidates) = index.get(window)
            && let Some(match_pos) = best_candidate_match(base, target, pos, prev_end, candidates)
        {
            let (adjusted_pos, start, mlen) =
                extend_match_bounds(base, target, &mut cur_lit, pos, match_pos);
            if !cur_lit.is_empty() {
                kinds.push(0_u8);
                encode_varint_u64(&mut lens, u64::try_from(cur_lit.len())?);
                lits.extend_from_slice(&cur_lit);
                cur_lit.clear();
            }
            kinds.push(1_u8);
            encode_varint_u64(&mut lens, u64::try_from(mlen)?);
            let start_i64 = i64::try_from(start)?;
            let delta = start_i64
                .checked_sub(prev_end)
                .ok_or("copy delta offset underflow")?;
            encode_zigzag_i64(&mut offs, delta);
            if let (Some(t_chunk), Some(b_chunk)) = (
                target.get(adjusted_pos..adjusted_pos.saturating_add(mlen)),
                base.get(start..start.saturating_add(mlen)),
            ) {
                for (&tb, &bb) in t_chunk.iter().zip(b_chunk) {
                    diffs.push(tb.wrapping_sub(bb));
                }
            }
            prev_end = i64::try_from(start.saturating_add(mlen))?;
            copy_count = copy_count
                .checked_add(1)
                .ok_or("copy delta operation count overflow")?;
            pos = adjusted_pos.saturating_add(mlen);
        } else {
            if let Some(&byte) = target.get(pos) {
                cur_lit.push(byte);
            }
            pos = pos.saturating_add(1);
        }
    }
    if let Some(tail) = target.get(pos..) {
        cur_lit.extend_from_slice(tail);
    }
    if !cur_lit.is_empty() {
        kinds.push(0_u8);
        encode_varint_u64(&mut lens, u64::try_from(cur_lit.len())?);
        lits.extend_from_slice(&cur_lit);
    }

    let target_len = u32::try_from(target.len())?;
    let op_count = u32::try_from(kinds.len())?;
    let lits_len = u32::try_from(lits.len())?;
    let capacity = DELTA_MAGIC
        .len()
        .saturating_add(17)
        .saturating_add(kinds.len())
        .saturating_add(lens.len())
        .saturating_add(offs.len())
        .saturating_add(lits.len())
        .saturating_add(diffs.len());
    let mut out = Vec::with_capacity(capacity);
    out.extend_from_slice(DELTA_MAGIC);
    out.push(DELTA_MODE_DIFF);
    out.extend_from_slice(&target_len.to_le_bytes());
    out.extend_from_slice(&op_count.to_le_bytes());
    out.extend_from_slice(&copy_count.to_le_bytes());
    out.extend_from_slice(&lits_len.to_le_bytes());
    out.extend_from_slice(&kinds);
    out.extend_from_slice(&lens);
    out.extend_from_slice(&offs);
    out.extend_from_slice(&lits);
    out.extend_from_slice(&diffs);
    Ok(out)
}

fn read_u32_le(slice: &[u8], offset: usize) -> Result<usize, Box<dyn std::error::Error>> {
    let bytes: [u8; 4] = slice
        .get(offset..offset.saturating_add(4))
        .and_then(|chunk| chunk.try_into().ok())
        .ok_or("truncated core delta header")?;
    Ok(usize::try_from(u32::from_le_bytes(bytes))?)
}

fn decode_varint_u64(data: &[u8], cursor: &mut usize) -> Result<u64, Box<dyn std::error::Error>> {
    let mut value = 0_u64;
    let mut shift = 0_u32;
    loop {
        let byte = *data.get(*cursor).ok_or("truncated varint in core delta")?;
        *cursor = cursor
            .checked_add(1)
            .ok_or("cursor overflow in core delta")?;
        if shift >= 64 || (shift == 63 && byte > 1) {
            return Err("varint overflow in core delta".into());
        }
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
        shift = shift.saturating_add(7);
    }
}

fn decode_zigzag_i64(data: &[u8], cursor: &mut usize) -> Result<i64, Box<dyn std::error::Error>> {
    let raw = decode_varint_u64(data, cursor)?;
    let half = i64::try_from(raw >> 1)?;
    Ok(if raw & 1 == 0 { half } else { !half })
}

fn verify_copy_delta(
    base: &[u8],
    payload: &[u8],
    expected: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    let mode = *payload.get(8).ok_or("missing core delta mode")?;
    if payload.get(..8) != Some(DELTA_MAGIC.as_slice())
        || (mode != DELTA_MODE_COPY && mode != DELTA_MODE_DIFF)
    {
        return Err("invalid core delta header".into());
    }
    let has_diffs = mode == DELTA_MODE_DIFF;
    let target_len = read_u32_le(payload, 9)?;
    let op_count = read_u32_le(payload, 13)?;
    let copy_count = read_u32_le(payload, 17)?;
    let lits_len = read_u32_le(payload, 21)?;

    let mut cursor = 25_usize;
    let kinds_end = cursor
        .checked_add(op_count)
        .ok_or("core delta op count overflow")?;
    let kinds = payload
        .get(cursor..kinds_end)
        .ok_or("truncated core delta kinds")?;
    cursor = kinds_end;
    let mut lengths = Vec::with_capacity(op_count);
    for _ in 0..op_count {
        lengths.push(usize::try_from(decode_varint_u64(payload, &mut cursor)?)?);
    }
    let mut copy_deltas = Vec::with_capacity(copy_count);
    for _ in 0..copy_count {
        copy_deltas.push(decode_zigzag_i64(payload, &mut cursor)?);
    }
    let lits_end = cursor
        .checked_add(lits_len)
        .ok_or("core delta literal length overflow")?;
    let lits = payload
        .get(cursor..lits_end)
        .ok_or("truncated core delta literals")?;
    let diffs = payload.get(lits_end..).unwrap_or_default();
    if !has_diffs && !diffs.is_empty() {
        return Err("trailing bytes in core delta".into());
    }

    let mut out = Vec::with_capacity(target_len);
    let mut lit_cursor = 0_usize;
    let mut diff_cursor = 0_usize;
    let mut copy_cursor = 0_usize;
    let mut prev_end = 0_i64;
    for (&kind, &len) in kinds.iter().zip(&lengths) {
        if kind == 0 {
            let end = lit_cursor
                .checked_add(len)
                .ok_or("core delta literal cursor overflow")?;
            let chunk = lits
                .get(lit_cursor..end)
                .ok_or("core delta literal out of bounds")?;
            out.extend_from_slice(chunk);
            lit_cursor = end;
        } else if kind == 1 {
            let delta = *copy_deltas
                .get(copy_cursor)
                .ok_or("core delta copy count underflow")?;
            copy_cursor = copy_cursor.saturating_add(1);
            let start_i64 = prev_end
                .checked_add(delta)
                .ok_or("core delta copy offset overflow")?;
            let start = usize::try_from(start_i64)?;
            let end = start
                .checked_add(len)
                .ok_or("core delta copy end overflow")?;
            let chunk = base
                .get(start..end)
                .ok_or("core delta copy out of bounds")?;
            if has_diffs {
                let d_end = diff_cursor
                    .checked_add(len)
                    .ok_or("core delta diff cursor overflow")?;
                let d_chunk = diffs
                    .get(diff_cursor..d_end)
                    .ok_or("core delta diff slice out of bounds")?;
                for (&bb, &db) in chunk.iter().zip(d_chunk) {
                    out.push(bb.wrapping_add(db));
                }
                diff_cursor = d_end;
            } else {
                out.extend_from_slice(chunk);
            }
            prev_end = i64::try_from(end)?;
        } else {
            return Err("invalid core delta op kind".into());
        }
    }
    if copy_cursor != copy_count
        || lit_cursor != lits_len
        || (has_diffs && diff_cursor != diffs.len())
        || out != expected
    {
        return Err("core delta verification mismatch".into());
    }
    Ok(())
}

fn stable_hash(content: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in content {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn rust_hex(value: u64) -> String {
    let [byte0, byte1, byte2, byte3, byte4, byte5, byte6, byte7] = value.to_be_bytes();
    format!(
        "0x{byte0:02x}{byte1:02x}_{byte2:02x}{byte3:02x}_{byte4:02x}{byte5:02x}_{byte6:02x}{byte7:02x}"
    )
}
