//! Fast baseline-SSE2 `memcpy`, `memmove`, and `memset` overrides for static
//! `x86_64-unknown-linux-musl` builds.
//!
//! musl's `x86_64/memcpy.s` executes `rep movsq` on every call (even for
//! `0..7` byte copies) plus byte-by-byte `movsb` alignment and tail loops,
//! and `memmove.s` uses `std; rep movsb; cld` for backward overlapping copies.
//! Because `kipferl-runtime` links this object before `libc.a`, GNU `ld`
//! resolves all C and Rust `memcpy`/`memmove`/`memset` calls here instead of
//! pulling musl's slow archive members.
//!
//! Every instruction used here is part of the x86-64 baseline ISA (SSE2).

use core::arch::global_asm;

#[cfg(all(target_arch = "x86_64", target_env = "musl", not(kipferl_sanitizer)))]
global_asm!(
    ".globl memcpy",
    ".type memcpy,@function",
    ".set memcpy, kipferl_fast_memcpy",
    ".globl memmove",
    ".type memmove,@function",
    ".set memmove, kipferl_fast_memmove",
    ".globl memset",
    ".type memset,@function",
    ".set memset, kipferl_fast_memset",
);

global_asm!(
    ".section .text.fast_mem,\"ax\",@progbits",
    ".p2align 4",
    ".globl kipferl_fast_memcpy",
    ".type kipferl_fast_memcpy,@function",
    "kipferl_fast_memcpy:",
    "    mov rax, rdi",
    "    cmp rdx, 16",
    "    jae 2f",
    "    cmp rdx, 8",
    "    jb 1f",
    "    mov rcx, [rsi]",
    "    mov r8, [rsi + rdx - 8]",
    "    mov [rdi], rcx",
    "    mov [rdi + rdx - 8], r8",
    "    ret",
    "1:",
    "    cmp rdx, 4",
    "    jb 0f",
    "    mov ecx, [rsi]",
    "    mov r8d, [rsi + rdx - 4]",
    "    mov [rdi], ecx",
    "    mov [rdi + rdx - 4], r8d",
    "    ret",
    "0:",
    "    test rdx, rdx",
    "    je 9f",
    "    movzx ecx, byte ptr [rsi]",
    "    cmp rdx, 2",
    "    jb 8f",
    "    movzx r8d, word ptr [rsi + rdx - 2]",
    "    mov [rdi], cl",
    "    mov [rdi + rdx - 2], r8w",
    "    ret",
    "8:",
    "    mov [rdi], cl",
    "9:",
    "    ret",
    "2:",
    "    cmp rdx, 32",
    "    ja 3f",
    "    movdqu xmm0, [rsi]",
    "    movdqu xmm1, [rsi + rdx - 16]",
    "    movdqu [rdi], xmm0",
    "    movdqu [rdi + rdx - 16], xmm1",
    "    ret",
    "3:",
    "    cmp rdx, 64",
    "    ja 4f",
    "    movdqu xmm0, [rsi]",
    "    movdqu xmm1, [rsi + 16]",
    "    movdqu xmm2, [rsi + rdx - 32]",
    "    movdqu xmm3, [rsi + rdx - 16]",
    "    movdqu [rdi], xmm0",
    "    movdqu [rdi + 16], xmm1",
    "    movdqu [rdi + rdx - 32], xmm2",
    "    movdqu [rdi + rdx - 16], xmm3",
    "    ret",
    "4:",
    "    movdqu xmm4, [rsi + rdx - 64]",
    "    movdqu xmm5, [rsi + rdx - 48]",
    "    movdqu xmm6, [rsi + rdx - 32]",
    "    movdqu xmm7, [rsi + rdx - 16]",
    "    lea rcx, [rdi + rdx - 64]",
    "5:",
    "    movdqu xmm0, [rsi]",
    "    movdqu xmm1, [rsi + 16]",
    "    movdqu xmm2, [rsi + 32]",
    "    movdqu xmm3, [rsi + 48]",
    "    movdqu [rdi], xmm0",
    "    movdqu [rdi + 16], xmm1",
    "    movdqu [rdi + 32], xmm2",
    "    movdqu [rdi + 48], xmm3",
    "    add rsi, 64",
    "    add rdi, 64",
    "    cmp rdi, rcx",
    "    jb 5b",
    "    movdqu [rcx], xmm4",
    "    movdqu [rcx + 16], xmm5",
    "    movdqu [rcx + 32], xmm6",
    "    movdqu [rcx + 48], xmm7",
    "    ret",
    ".size kipferl_fast_memcpy, .-kipferl_fast_memcpy",
    ".p2align 4",
    ".globl kipferl_fast_memmove",
    ".type kipferl_fast_memmove,@function",
    "kipferl_fast_memmove:",
    "    mov rax, rdi",
    "    mov rcx, rdi",
    "    sub rcx, rsi",
    "    cmp rcx, rdx",
    "    jae kipferl_fast_memcpy",
    "    cmp rdx, 64",
    "    jbe kipferl_fast_memcpy",
    "    movdqu xmm4, [rsi]",
    "    movdqu xmm5, [rsi + 16]",
    "    movdqu xmm6, [rsi + 32]",
    "    movdqu xmm7, [rsi + 48]",
    "    lea r8, [rsi + rdx]",
    "    lea r9, [rdi + rdx]",
    "    lea rcx, [rdi + 64]",
    "6:",
    "    sub r8, 64",
    "    sub r9, 64",
    "    movdqu xmm0, [r8]",
    "    movdqu xmm1, [r8 + 16]",
    "    movdqu xmm2, [r8 + 32]",
    "    movdqu xmm3, [r8 + 48]",
    "    movdqu [r9], xmm0",
    "    movdqu [r9 + 16], xmm1",
    "    movdqu [r9 + 32], xmm2",
    "    movdqu [r9 + 48], xmm3",
    "    cmp r9, rcx",
    "    ja 6b",
    "    movdqu [rdi], xmm4",
    "    movdqu [rdi + 16], xmm5",
    "    movdqu [rdi + 32], xmm6",
    "    movdqu [rdi + 48], xmm7",
    "    ret",
    ".size kipferl_fast_memmove, .-kipferl_fast_memmove",
    ".p2align 4",
    ".globl kipferl_fast_memset",
    ".type kipferl_fast_memset,@function",
    "kipferl_fast_memset:",
    "    mov rax, rdi",
    "    movzx ecx, sil",
    "    mov r8, 0x0101010101010101",
    "    imul rcx, r8",
    "    cmp rdx, 16",
    "    jae 12f",
    "    cmp rdx, 8",
    "    jb 11f",
    "    mov [rdi], rcx",
    "    mov [rdi + rdx - 8], rcx",
    "    ret",
    "11:",
    "    cmp rdx, 4",
    "    jb 10f",
    "    mov [rdi], ecx",
    "    mov [rdi + rdx - 4], ecx",
    "    ret",
    "10:",
    "    test rdx, rdx",
    "    je 19f",
    "    mov [rdi], cl",
    "    cmp rdx, 2",
    "    jb 19f",
    "    mov [rdi + rdx - 2], cx",
    "19:",
    "    ret",
    "12:",
    "    movq xmm0, rcx",
    "    punpcklqdq xmm0, xmm0",
    "    cmp rdx, 32",
    "    ja 13f",
    "    movdqu [rdi], xmm0",
    "    movdqu [rdi + rdx - 16], xmm0",
    "    ret",
    "13:",
    "    cmp rdx, 64",
    "    ja 14f",
    "    movdqu [rdi], xmm0",
    "    movdqu [rdi + 16], xmm0",
    "    movdqu [rdi + rdx - 32], xmm0",
    "    movdqu [rdi + rdx - 16], xmm0",
    "    ret",
    "14:",
    "    lea rcx, [rdi + rdx - 64]",
    "15:",
    "    movdqu [rdi], xmm0",
    "    movdqu [rdi + 16], xmm0",
    "    movdqu [rdi + 32], xmm0",
    "    movdqu [rdi + 48], xmm0",
    "    add rdi, 64",
    "    cmp rdi, rcx",
    "    jb 15b",
    "    movdqu [rcx], xmm0",
    "    movdqu [rcx + 16], xmm0",
    "    movdqu [rcx + 32], xmm0",
    "    movdqu [rcx + 48], xmm0",
    "    ret",
    ".size kipferl_fast_memset, .-kipferl_fast_memset",
);

#[cfg(test)]
mod tests {
    use core::ffi::{c_int, c_void};

    unsafe extern "C" {
        fn kipferl_fast_memcpy(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void;
        fn kipferl_fast_memmove(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void;
        fn kipferl_fast_memset(dst: *mut c_void, c: c_int, n: usize) -> *mut c_void;
    }

    const GUARD: usize = 64;
    const CANARY: u8 = 0xA5;

    fn pattern_byte(index: usize) -> u8 {
        index.wrapping_mul(131).wrapping_add(17).to_le_bytes()[0]
    }

    fn verify_memcpy_case(
        src_buf: &[u8],
        dst_buf: &mut [u8],
        dst_off: usize,
        src_off: usize,
        len: usize,
    ) {
        let start = GUARD.saturating_add(dst_off);
        let end = start.saturating_add(len);
        let prefix_start = start.saturating_sub(GUARD);
        let suffix_end = end.saturating_add(GUARD);
        let src_end = src_off.saturating_add(len);
        dst_buf[prefix_start..suffix_end].fill(CANARY);

        let dst_ptr = dst_buf[start..].as_mut_ptr().cast::<c_void>();
        let src_ptr = src_buf[src_off..].as_ptr().cast::<c_void>();
        // SAFETY: `dst_buf` has at least `len` bytes starting at `start` and
        // `src_buf` has at least `len` bytes starting at `src_off`; buffers are
        // distinct allocations.
        let ret = unsafe { kipferl_fast_memcpy(dst_ptr, src_ptr, len) };
        assert_eq!(ret, dst_ptr, "memcpy return pointer mismatch for len={len}");
        assert!(
            dst_buf[prefix_start..start].iter().all(|&b| b == CANARY),
            "memcpy corrupted prefix guard for len={len} dst_off={dst_off} src_off={src_off}"
        );
        assert_eq!(
            &dst_buf[start..end],
            &src_buf[src_off..src_end],
            "memcpy content mismatch for len={len} dst_off={dst_off} src_off={src_off}"
        );
        assert!(
            dst_buf[end..suffix_end].iter().all(|&b| b == CANARY),
            "memcpy corrupted suffix guard for len={len} dst_off={dst_off} src_off={src_off}"
        );
    }

    fn verify_memmove_case(
        buf: &mut [u8],
        reference: &mut [u8],
        base: usize,
        dst_rel: usize,
        src_rel: usize,
        len: usize,
    ) {
        let span = dst_rel.max(src_rel).saturating_add(len);
        let window_start = base.saturating_sub(GUARD);
        let window_end = base.saturating_add(span).saturating_add(GUARD);
        let src_start = base.saturating_add(src_rel);
        let src_end = src_start.saturating_add(len);
        let dst_start = base.saturating_add(dst_rel);

        for (i, slot) in buf[window_start..window_end].iter_mut().enumerate() {
            *slot = pattern_byte(i ^ len);
        }
        reference[window_start..window_end].copy_from_slice(&buf[window_start..window_end]);
        reference.copy_within(src_start..src_end, dst_start);

        let dst_ptr = buf[dst_start..].as_mut_ptr().cast::<c_void>();
        let src_ptr = buf[src_start..].as_ptr().cast::<c_void>();
        // SAFETY: Both `[dst_start .. +len]` and `[src_start .. +len]`
        // lie strictly inside `buf`, and `memmove` permits arbitrary overlap.
        let ret = unsafe { kipferl_fast_memmove(dst_ptr, src_ptr, len) };
        assert_eq!(
            ret, dst_ptr,
            "memmove return pointer mismatch for len={len} dst_rel={dst_rel} src_rel={src_rel}"
        );
        assert_eq!(
            &buf[window_start..window_end],
            &reference[window_start..window_end],
            "memmove mismatch for len={len} base={base} dst_rel={dst_rel} src_rel={src_rel}"
        );
    }

    fn verify_memset_case(buf: &mut [u8], dst_off: usize, len: usize, fill_arg: c_int) {
        let start = GUARD.saturating_add(dst_off);
        let end = start.saturating_add(len);
        let prefix_start = start.saturating_sub(GUARD);
        let suffix_end = end.saturating_add(GUARD);
        let expected_byte = fill_arg.to_le_bytes()[0];
        buf[prefix_start..suffix_end].fill(CANARY);

        let dst_ptr = buf[start..].as_mut_ptr().cast::<c_void>();
        // SAFETY: `buf` has at least `len` writable bytes starting at `start`.
        let ret = unsafe { kipferl_fast_memset(dst_ptr, fill_arg, len) };
        assert_eq!(ret, dst_ptr, "memset return pointer mismatch for len={len}");
        assert!(
            buf[prefix_start..start].iter().all(|&b| b == CANARY),
            "memset corrupted prefix guard for len={len} dst_off={dst_off}"
        );
        assert!(
            buf[start..end].iter().all(|&b| b == expected_byte),
            "memset content mismatch for len={len} dst_off={dst_off}"
        );
        assert!(
            buf[end..suffix_end].iter().all(|&b| b == CANARY),
            "memset corrupted suffix guard for len={len} dst_off={dst_off}"
        );
    }

    #[test]
    fn memcpy_matches_reference_for_all_sizes_and_offsets() {
        let max_small = 1100usize;
        let src: Vec<u8> = (0..max_small.saturating_add(128))
            .map(pattern_byte)
            .collect();
        let mut dst = vec![
            CANARY;
            max_small
                .saturating_add(GUARD.saturating_mul(2))
                .saturating_add(128)
        ];

        // Every size 0..=1100 across all 64 dst and 64 src offsets.
        for len in 0..=max_small {
            for off in 0..64usize {
                let paired = off.wrapping_mul(7).wrapping_add(len) & 63;
                verify_memcpy_case(&src, &mut dst, off, paired, len);
                verify_memcpy_case(&src, &mut dst, paired, off, len);
            }
        }

        // Full 64 x 64 offset matrix at every branch and loop boundary.
        let boundaries = (0..=135).chain([
            191, 192, 193, 255, 256, 257, 511, 512, 513, 1023, 1024, 1025, 1100,
        ]);
        for len in boundaries {
            for dst_off in 0..64 {
                for src_off in 0..64 {
                    verify_memcpy_case(&src, &mut dst, dst_off, src_off, len);
                }
            }
        }

        // Large sizes with varied alignments.
        let large_sizes = [4095, 4096, 4097, 16_384, 65_535, 65_536, 65_537, 262_144];
        let large_src: Vec<u8> = (0..262_144usize.saturating_add(128))
            .map(pattern_byte)
            .collect();
        let mut large_dst = vec![
            CANARY;
            262_144usize
                .saturating_add(GUARD.saturating_mul(2))
                .saturating_add(128)
        ];
        for &len in &large_sizes {
            for off in [0usize, 1, 3, 7, 8, 15, 16, 31, 32, 47, 63] {
                verify_memcpy_case(
                    &large_src,
                    &mut large_dst,
                    off,
                    off.wrapping_add(13) & 63,
                    len,
                );
            }
        }
    }

    #[test]
    fn memmove_matches_reference_for_all_sizes_offsets_and_overlaps() {
        let max_small = 1100usize;
        let capacity = max_small
            .saturating_mul(2)
            .saturating_add(GUARD.saturating_mul(4))
            .saturating_add(128);
        let mut buf = vec![0u8; capacity];
        let mut reference = vec![0u8; capacity];

        // Every size 0..=1100 with self, forward, backward, and non-overlapping moves
        // across all offsets 0..64.
        for len in 0..=max_small {
            let base_off = GUARD.saturating_add(len & 63);
            // Self-overlap (dst == src).
            verify_memmove_case(&mut buf, &mut reference, base_off, 0, 0, len);
            // All shifts 1..=64 in both overlap directions.
            for shift in 1..=64usize {
                let base = GUARD.saturating_add(shift);
                verify_memmove_case(&mut buf, &mut reference, base, 0, shift, len);
                verify_memmove_case(&mut buf, &mut reference, base, shift, 0, len);
            }
            if len > 65 {
                for shift in [
                    65,
                    len >> 1,
                    len.saturating_sub(1),
                    len,
                    len.saturating_add(7),
                ] {
                    verify_memmove_case(&mut buf, &mut reference, base_off, 0, shift, len);
                    verify_memmove_case(&mut buf, &mut reference, base_off, shift, 0, len);
                }
            }
        }

        // Full 64 x 64 relative-offset matrix at key boundaries (covers all
        // forward/backward/self overlaps and alignments simultaneously).
        for len in (0..=135).chain([192, 256, 512, 1024, 1100]) {
            for dst_rel in 0..64 {
                for src_rel in 0..64 {
                    verify_memmove_case(&mut buf, &mut reference, GUARD, dst_rel, src_rel, len);
                }
            }
        }

        // Large sizes with forward, backward, self, and disjoint overlaps.
        let large_cap = 262_144usize
            .saturating_add(4096)
            .saturating_add(GUARD.saturating_mul(4));
        let mut large_buf = vec![0u8; large_cap];
        let mut large_ref = vec![0u8; large_cap];
        for len in [4095, 4096, 4097, 65_536, 262_144] {
            for shift in [0usize, 1, 7, 15, 16, 31, 32, 63, 64, 65, 128, 1000] {
                let base = GUARD.saturating_add(shift & 63);
                verify_memmove_case(&mut large_buf, &mut large_ref, base, 0, shift, len);
                verify_memmove_case(&mut large_buf, &mut large_ref, base, shift, 0, len);
            }
        }
    }

    #[test]
    fn memset_matches_reference_for_all_sizes_and_offsets() {
        let max_small = 1100usize;
        let mut buf = vec![
            CANARY;
            max_small
                .saturating_add(GUARD.saturating_mul(2))
                .saturating_add(128)
        ];

        for len in 0..=max_small {
            let fill = match len & 3 {
                0 => 0x00,
                1 => 0xFF,
                2 => 0x5A,
                _ => 0x1234_56AB,
            };
            for off in 0..64 {
                verify_memset_case(&mut buf, off, len, fill);
            }
        }

        let mut large_buf = vec![
            CANARY;
            262_144usize
                .saturating_add(GUARD.saturating_mul(2))
                .saturating_add(128)
        ];
        for len in [4095, 4096, 4097, 65_535, 65_536, 65_537, 262_144] {
            for off in 0..64 {
                verify_memset_case(&mut large_buf, off, len, 0x7E);
            }
        }
    }
}
