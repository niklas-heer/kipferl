//! Small macOS runtimes for tests, so that the packaging for macOS is tested on
//! every host and does not depend on the age of the tracked runtime assets.
//!
//! They have the load commands that `kipferl build` reads and changes, in the
//! order that Apple's linker writes. They cannot run.

pub const ARM64: u32 = 0x0100_000c;
pub const X86_64: u32 = 0x0100_0007;

/// How the linker left room for the payload.
#[derive(Debug, Clone, Copy)]
pub enum Room {
    /// Kipferl 0.10: a `__KIPFERL,__payload` section to fill.
    Section,
    /// No section, but this much free space after the load commands.
    Padding(usize),
}

const BASE: u64 = 0x1_0000_0000;
const LINKEDIT_SIZE: usize = 128;
const OLD_SIGNATURE_SIZE: usize = 64;

/// A runtime whose code is `code`. Like Apple's linker, only the ARM64 one has a
/// signature already.
#[expect(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "A layout of a few kilobytes from fixed test values; a mistake must fail the test immediately"
)]
pub fn runtime(cpu: u32, room: Room, code: &[u8]) -> Vec<u8> {
    let page = if cpu == ARM64 { 0x4000 } else { 0x1000 };
    let has_section = matches!(room, Room::Section);
    let linkedit = if has_section { 2 * page } else { page };
    let signature = if cpu == ARM64 { OLD_SIGNATURE_SIZE } else { 0 };
    let linkedit_size = LINKEDIT_SIZE + signature;

    // Every command but the one for `__TEXT`, which needs their total size.
    let mut rest = Vec::new();
    let mut count = 4;
    if has_section {
        rest.extend(segment("__KIPFERL", page, page, page, 1));
        rest.extend(section("__payload", "__KIPFERL", page, 8));
        count += 1;
    }
    rest.extend(segment("__LINKEDIT", linkedit, page, linkedit_size, 0));
    // LC_SYMTAB with an empty symbol table and string table.
    for field in [0x2, 24, small(linkedit), 0, small(linkedit + 64), 0] {
        rest.extend(field.to_le_bytes());
    }
    if signature != 0 {
        // LC_CODE_SIGNATURE
        for field in [0x1d, 16, small(linkedit + LINKEDIT_SIZE), small(signature)] {
            rest.extend(field.to_le_bytes());
        }
        count += 1;
    }

    let mut commands = segment("__PAGEZERO", 0, 0, 0, 0);
    // It covers the addresses below the program and has no content.
    commands[24..40].copy_from_slice(&[0_u64.to_le_bytes(), BASE.to_le_bytes()].concat());
    commands.extend(segment("__TEXT", 0, page, page, 1));
    let commands_size = commands.len() + 80 + rest.len();
    let padding = match room {
        Room::Section => 256,
        Room::Padding(padding) => padding,
    };
    let code_offset = 32 + commands_size + padding;
    assert!(code_offset + code.len() <= page, "the code is too long");
    commands.extend(section("__text", "__TEXT", code_offset, code.len()));
    commands.extend(rest);
    assert_eq!(commands.len(), commands_size);

    let mut image = vec![0; linkedit + linkedit_size];
    // MH_MAGIC_64, processor, any model, MH_EXECUTE, commands, no flags.
    let header = [0xfeed_facf, cpu, 0, 2, count, small(commands_size), 0, 0];
    let header: Vec<u8> = header.into_iter().flat_map(u32::to_le_bytes).collect();
    image[..32].copy_from_slice(&header);
    image[32..32 + commands_size].copy_from_slice(&commands);
    image[code_offset..code_offset + code.len()].copy_from_slice(code);
    if has_section {
        image[page..page + 8].copy_from_slice(&kipferl_format::V2_MACHO_PLACEHOLDER);
    }
    image[linkedit..linkedit + LINKEDIT_SIZE].fill(0xaa);
    image
}

/// `LC_SEGMENT_64`, for content at the same distance in the file and in memory.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "A layout of a few kilobytes from fixed test values; a mistake must fail the test immediately"
)]
fn segment(name: &str, offset: usize, memory: usize, size: usize, sections: u32) -> Vec<u8> {
    let mut command = Vec::new();
    command.extend(0x19_u32.to_le_bytes());
    command.extend((72 + 80 * sections).to_le_bytes());
    command.extend(fixed(name));
    for field in [BASE + long(offset), long(memory), long(offset), long(size)] {
        command.extend(field.to_le_bytes());
    }
    let protection: u32 = if name == "__TEXT" { 5 } else { 1 };
    for field in [protection, protection, sections, 0] {
        command.extend(field.to_le_bytes());
    }
    command
}

#[expect(
    clippy::arithmetic_side_effects,
    reason = "A layout of a few kilobytes from fixed test values; a mistake must fail the test immediately"
)]
fn section(name: &str, segment: &str, offset: usize, size: usize) -> Vec<u8> {
    let mut description = [fixed(name), fixed(segment)].concat();
    description.extend((BASE + long(offset)).to_le_bytes());
    description.extend(long(size).to_le_bytes());
    description.extend(small(offset).to_le_bytes());
    description.resize(80, 0);
    description
}

#[expect(
    clippy::indexing_slicing,
    reason = "A layout of a few kilobytes from fixed test values; a mistake must fail the test immediately"
)]
fn fixed(name: &str) -> [u8; 16] {
    let mut bytes = [0; 16];
    bytes[..name.len()].copy_from_slice(name.as_bytes());
    bytes
}

#[expect(
    clippy::expect_used,
    reason = "A layout of a few kilobytes from fixed test values; a mistake must fail the test immediately"
)]
fn small(value: usize) -> u32 {
    u32::try_from(value).expect("a small file")
}

#[expect(
    clippy::expect_used,
    reason = "A layout of a few kilobytes from fixed test values; a mistake must fail the test immediately"
)]
fn long(value: usize) -> u64 {
    u64::try_from(value).expect("a small file")
}
