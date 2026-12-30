//! Reproducible `.tar.gz` archives.
//!
//! The same content always gives the same bytes: the order is the caller's, and
//! owners, times and the compressor's header never depend on this machine.
use std::io::{self, Write};

use flate2::{Compression, GzBuilder};

const BLOCK: usize = 512;
/// 1980-01-01. Some tools warn about files from 1970.
const MODIFIED: u64 = 315_532_800;

pub struct Entry<'a> {
    pub path: String,
    pub content: &'a [u8],
    pub mode: u32,
}

/// Pack `entries` into one compressed archive below the directory `directory`.
pub fn pack(directory: &str, entries: &[Entry<'_>]) -> io::Result<Vec<u8>> {
    let mut encoder = GzBuilder::new()
        .mtime(0)
        .write(Vec::new(), Compression::best());
    encoder.write_all(&header(&format!("{directory}/"), 0, 0o755, b'5')?)?;
    for entry in entries {
        let size = u64::try_from(entry.content.len()).map_err(io::Error::other)?;
        let path = format!("{directory}/{}", entry.path);
        encoder.write_all(&header(&path, size, entry.mode, b'0')?)?;
        encoder.write_all(entry.content)?;
        let padding = entry.content.len().next_multiple_of(BLOCK);
        encoder.write_all(&vec![0; padding.saturating_sub(entry.content.len())])?;
    }
    // Two empty blocks end an archive.
    encoder.write_all(&[0; BLOCK])?;
    encoder.write_all(&[0; BLOCK])?;
    encoder.finish()
}

/// One POSIX ustar header.
fn header(path: &str, size: u64, mode: u32, kind: u8) -> io::Result<Vec<u8>> {
    if path.len() > 100 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("'{path}' is too long for an archive; use a shorter name or version"),
        ));
    }
    let build = |checksum: &str| {
        let mut block = Vec::with_capacity(BLOCK);
        field(&mut block, path, 100);
        field(&mut block, &format!("{mode:07o}"), 8);
        field(&mut block, "0000000", 8);
        field(&mut block, "0000000", 8);
        field(&mut block, &format!("{size:011o}"), 12);
        field(&mut block, &format!("{MODIFIED:011o}"), 12);
        block.extend_from_slice(checksum.as_bytes());
        block.push(kind);
        field(&mut block, "", 100);
        block.extend_from_slice(b"ustar\x0000");
        field(&mut block, "root", 32);
        field(&mut block, "root", 32);
        field(&mut block, "0000000", 8);
        field(&mut block, "0000000", 8);
        block.resize(BLOCK, 0);
        block
    };
    // The checksum is taken with its own field filled with spaces.
    let sum: u32 = build("        ").iter().map(|byte| u32::from(*byte)).sum();
    Ok(build(&format!("{sum:06o}\0 ")))
}

fn field(block: &mut Vec<u8>, value: &str, width: usize) {
    let end = block.len().saturating_add(width);
    block.extend_from_slice(value.as_bytes());
    block.resize(end, 0);
}

#[cfg(test)]
mod tests {
    use super::{Entry, header, pack};
    use std::io::Write;
    use std::process::{Command, Stdio};

    #[test]
    fn system_tar_reads_names_modes_and_sizes() {
        let archive = pack(
            "app-1.0.0-linux-x86_64",
            &[
                Entry {
                    path: "app".to_owned(),
                    content: b"#!/bin/sh\n",
                    mode: 0o755,
                },
                Entry {
                    path: "LICENSE".to_owned(),
                    content: &[b'x'; 512],
                    mode: 0o644,
                },
            ],
        )
        .expect("pack");
        let mut tar = Command::new("tar")
            .args(["-tvzf", "-"])
            .env("TZ", "UTC")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start tar");
        tar.stdin
            .take()
            .expect("stdin")
            .write_all(&archive)
            .expect("send archive");
        let output = tar.wait_with_output().expect("list archive");
        assert!(output.status.success());
        let listing = String::from_utf8(output.stdout).expect("UTF-8 listing");
        let lines: Vec<_> = listing.lines().collect();
        assert_eq!(lines.len(), 3, "{listing}");
        assert!(lines[0].starts_with("drwxr-xr-x"), "{listing}");
        assert!(lines[1].starts_with("-rwxr-xr-x"), "{listing}");
        assert!(
            lines[1].ends_with("app-1.0.0-linux-x86_64/app"),
            "{listing}"
        );
        assert!(lines[2].starts_with("-rw-r--r--"), "{listing}");
        assert!(lines[2].contains(" 512 "), "{listing}");
    }

    #[test]
    fn names_that_do_not_fit_a_header_are_refused() {
        assert_eq!(
            header(&"n".repeat(100), 0, 0o644, b'0')
                .expect("fits")
                .len(),
            512
        );
        assert!(header(&"n".repeat(101), 0, 0o644, b'0').is_err());
    }
}
