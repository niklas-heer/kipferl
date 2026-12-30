//! The Mersenne Twister with the seeding of `CPython`'s `random` module.
#![expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "Every index is below the fixed array length by its loop or remainder, and sums that can wrap say so."
)]

const SIZE: usize = 624;

#[derive(Clone, Copy)]
#[repr(C)]
pub(super) struct Twister {
    words: [u32; SIZE],
    index: usize,
}

impl Twister {
    /// A generator that nobody seeded. Like the one of `CPython` it gives zeros.
    pub(super) const UNSEEDED: Self = Self {
        words: [0; SIZE],
        index: 0,
    };

    /// `init_by_array` of the reference implementation. The key is not empty.
    pub(super) fn from_key(key: &[u32]) -> Self {
        let mut words = [19_650_218_u32; SIZE];
        let mix = |word: u32| word ^ (word >> 30);
        let mut position = 0_u32;
        for index in 1..SIZE {
            position = position.wrapping_add(1);
            words[index] = mix(words[index - 1])
                .wrapping_mul(1_812_433_253)
                .wrapping_add(position);
        }
        let mut index = 1;
        let mut step = |words: &mut [u32; SIZE], factor: u32, add: u32| {
            words[index] =
                (words[index] ^ mix(words[index - 1]).wrapping_mul(factor)).wrapping_add(add);
            index += 1;
            if index == SIZE {
                words[0] = words[SIZE - 1];
                index = 1;
            }
            u32::try_from(index).unwrap_or(0)
        };
        let numbered = key.iter().zip(0_u32..);
        for (word, number) in numbered.cycle().take(SIZE.max(key.len())) {
            step(&mut words, 1_664_525, word.wrapping_add(number));
        }
        let mut position = u32::try_from(SIZE.max(key.len()) % (SIZE - 1) + 1).unwrap_or(0);
        for _ in 1..SIZE {
            position = step(&mut words, 1_566_083_941, position.wrapping_neg());
        }
        words[0] = 0x8000_0000;
        Self { words, index: SIZE }
    }

    /// The words and the index, as `random.getstate()` shows them.
    pub(super) fn state(&self) -> impl Iterator<Item = u32> {
        let index = u32::try_from(self.index).unwrap_or(0);
        self.words.iter().copied().chain([index])
    }

    /// The generator with a state from `state()`.
    pub(super) fn from_state(state: &[u32]) -> Option<Self> {
        let (index, words) = state.split_last()?;
        let index = usize::try_from(*index).ok()?;
        let words = words.try_into().ok()?;
        (index <= SIZE).then_some(Self { words, index })
    }

    fn next(&mut self) -> u32 {
        if self.index >= SIZE {
            for index in 0..SIZE {
                let word = (self.words[index] & 0x8000_0000)
                    | (self.words[(index + 1) % SIZE] & 0x7fff_ffff);
                let twist = if word & 1 == 0 { 0 } else { 0x9908_b0df };
                self.words[index] = self.words[(index + 397) % SIZE] ^ (word >> 1) ^ twist;
            }
            self.index = 0;
        }
        let mut word = self.words[self.index];
        self.index += 1;
        word ^= word >> 11;
        word ^= (word << 7) & 0x9d2c_5680;
        word ^= (word << 15) & 0xefc6_0000;
        word ^ (word >> 18)
    }

    /// A number from 0 up to but not including 1.
    pub(super) fn random(&mut self) -> f64 {
        let high = f64::from(self.next() >> 5);
        let low = f64::from(self.next() >> 6);
        high.mul_add(67_108_864.0, low) / 9_007_199_254_740_992.0
    }

    /// A number with `count` random bits, at most 64.
    pub(super) fn bits(&mut self, count: u32) -> u64 {
        match count {
            0 => 0,
            1..=32 => u64::from(self.next() >> (32 - count)),
            _ => {
                let low = u64::from(self.next());
                low | u64::from(self.next() >> (64 - count.min(64))) << 32
            }
        }
    }

    /// A number from 0 to `limit`, including both. `limit` is below 2^64 - 1.
    pub(super) fn up_to(&mut self, limit: u64) -> u64 {
        let count = u64::BITS - limit.saturating_add(1).leading_zeros();
        loop {
            let value = self.bits(count);
            if value <= limit {
                return value;
            }
        }
    }
}

/// The key for a text: the text and its SHA-512 as one large number.
/// `CPython`'s `hash()` of a float as the unsigned number that seeds use. The
/// hash is the value modulo the prime 2**61 - 1. Not-a-number gives 0.
pub(super) fn float_hash(value: f64) -> u64 {
    const BITS: u32 = 61;
    const PRIME: u64 = (1 << BITS) - 1;
    let bits = value.to_bits();
    let fraction = bits & ((1 << 52) - 1);
    let hash = if value.is_nan() {
        0
    } else if value.is_infinite() {
        314_159
    } else {
        // The value is mantissa * 2**(exponent - 1075). A power of two only
        // rotates a number of 61 bits.
        let exponent = i32::try_from(bits >> 52 & 0x7ff).unwrap_or(0);
        let mantissa = if exponent == 0 {
            fraction
        } else {
            fraction | 1 << 52
        };
        let shift = exponent
            .max(1)
            .saturating_sub(1075)
            .rem_euclid(61)
            .unsigned_abs();
        (mantissa << shift & PRIME) | mantissa >> BITS.saturating_sub(shift)
    };
    if value.is_sign_positive() {
        return hash;
    }
    // -1 marks an error in CPython, so no hash has that value.
    match hash {
        1 => 2_u64.wrapping_neg(),
        _ => hash.wrapping_neg(),
    }
}

pub(super) fn text_key(mut text: Vec<u8>) -> Vec<u32> {
    let digest = sha512(&text);
    text.extend(digest);
    text.reverse();
    while text.last() == Some(&0) {
        text.pop();
    }
    text.chunks(4)
        .map(|chunk| {
            chunk
                .iter()
                .rev()
                .fold(0, |word, byte| word << 8 | u32::from(*byte))
        })
        .collect()
}

/// SHA-512, because the core runtime has no hash library.
#[expect(
    clippy::many_single_char_names,
    reason = "The standard names the eight working variables a to h."
)]
fn sha512(text: &[u8]) -> [u8; 64] {
    let mut message = text.to_vec();
    message.push(0x80);
    while message.len() % 128 != 112 {
        message.push(0);
    }
    let bits = u128::try_from(text.len()).unwrap_or(0) * 8;
    message.extend(bits.to_be_bytes());
    let mut hash = INITIAL;
    for block in message.as_chunks::<128>().0 {
        let mut words = [0_u64; 80];
        for (word, bytes) in words.iter_mut().zip(block.as_chunks::<8>().0) {
            *word = u64::from_be_bytes(*bytes);
        }
        for index in 16..80 {
            let (a, b) = (words[index - 15], words[index - 2]);
            words[index] = words[index - 16]
                .wrapping_add(a.rotate_right(1) ^ a.rotate_right(8) ^ (a >> 7))
                .wrapping_add(words[index - 7])
                .wrapping_add(b.rotate_right(19) ^ b.rotate_right(61) ^ (b >> 6));
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = hash;
        for (word, constant) in words.iter().zip(ROUNDS) {
            let first = h
                .wrapping_add(e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41))
                .wrapping_add((e & f) ^ (!e & g))
                .wrapping_add(constant)
                .wrapping_add(*word);
            let second = (a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39))
                .wrapping_add((a & b) ^ (a & c) ^ (b & c));
            (h, g, f, e) = (g, f, e, d.wrapping_add(first));
            (d, c, b, a) = (c, b, a, first.wrapping_add(second));
        }
        for (total, value) in hash.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *total = total.wrapping_add(value);
        }
    }
    let mut output = [0; 64];
    for (bytes, word) in output.as_chunks_mut::<8>().0.iter_mut().zip(hash) {
        *bytes = word.to_be_bytes();
    }
    output
}

/// The fractions of the square roots of the first 8 primes.
#[rustfmt::skip]
const INITIAL: [u64; 8] = [
    0x6a09_e667_f3bc_c908, 0xbb67_ae85_84ca_a73b, 0x3c6e_f372_fe94_f82b, 0xa54f_f53a_5f1d_36f1,
    0x510e_527f_ade6_82d1, 0x9b05_688c_2b3e_6c1f, 0x1f83_d9ab_fb41_bd6b, 0x5be0_cd19_137e_2179,
];

/// The fractions of the cube roots of the first 80 primes.
#[rustfmt::skip]
const ROUNDS: [u64; 80] = [
    0x428a_2f98_d728_ae22, 0x7137_4491_23ef_65cd, 0xb5c0_fbcf_ec4d_3b2f, 0xe9b5_dba5_8189_dbbc,
    0x3956_c25b_f348_b538, 0x59f1_11f1_b605_d019, 0x923f_82a4_af19_4f9b, 0xab1c_5ed5_da6d_8118,
    0xd807_aa98_a303_0242, 0x1283_5b01_4570_6fbe, 0x2431_85be_4ee4_b28c, 0x550c_7dc3_d5ff_b4e2,
    0x72be_5d74_f27b_896f, 0x80de_b1fe_3b16_96b1, 0x9bdc_06a7_25c7_1235, 0xc19b_f174_cf69_2694,
    0xe49b_69c1_9ef1_4ad2, 0xefbe_4786_384f_25e3, 0x0fc1_9dc6_8b8c_d5b5, 0x240c_a1cc_77ac_9c65,
    0x2de9_2c6f_592b_0275, 0x4a74_84aa_6ea6_e483, 0x5cb0_a9dc_bd41_fbd4, 0x76f9_88da_8311_53b5,
    0x983e_5152_ee66_dfab, 0xa831_c66d_2db4_3210, 0xb003_27c8_98fb_213f, 0xbf59_7fc7_beef_0ee4,
    0xc6e0_0bf3_3da8_8fc2, 0xd5a7_9147_930a_a725, 0x06ca_6351_e003_826f, 0x1429_2967_0a0e_6e70,
    0x27b7_0a85_46d2_2ffc, 0x2e1b_2138_5c26_c926, 0x4d2c_6dfc_5ac4_2aed, 0x5338_0d13_9d95_b3df,
    0x650a_7354_8baf_63de, 0x766a_0abb_3c77_b2a8, 0x81c2_c92e_47ed_aee6, 0x9272_2c85_1482_353b,
    0xa2bf_e8a1_4cf1_0364, 0xa81a_664b_bc42_3001, 0xc24b_8b70_d0f8_9791, 0xc76c_51a3_0654_be30,
    0xd192_e819_d6ef_5218, 0xd699_0624_5565_a910, 0xf40e_3585_5771_202a, 0x106a_a070_32bb_d1b8,
    0x19a4_c116_b8d2_d0c8, 0x1e37_6c08_5141_ab53, 0x2748_774c_df8e_eb99, 0x34b0_bcb5_e19b_48a8,
    0x391c_0cb3_c5c9_5a63, 0x4ed8_aa4a_e341_8acb, 0x5b9c_ca4f_7763_e373, 0x682e_6ff3_d6b2_b8a3,
    0x748f_82ee_5def_b2fc, 0x78a5_636f_4317_2f60, 0x84c8_7814_a1f0_ab72, 0x8cc7_0208_1a64_39ec,
    0x90be_fffa_2363_1e28, 0xa450_6ceb_de82_bde9, 0xbef9_a3f7_b2c6_7915, 0xc671_78f2_e372_532b,
    0xca27_3ece_ea26_619c, 0xd186_b8c7_21c0_c207, 0xeada_7dd6_cde0_eb1e, 0xf57d_4f7f_ee6e_d178,
    0x06f0_67aa_7217_6fba, 0x0a63_7dc5_a2c8_98a6, 0x113f_9804_bef9_0dae, 0x1b71_0b35_131c_471b,
    0x28db_77f5_2304_7d84, 0x32ca_ab7b_40c7_2493, 0x3c9e_be0a_15c9_bebc, 0x431d_67c4_9c10_0d4c,
    0x4cc5_d4be_cb3e_42b6, 0x597f_299c_fc65_7e2a, 0x5fcb_6fab_3ad6_faec, 0x6c44_198c_4a47_5817,
];

#[cfg(test)]
mod tests {
    use super::{Twister, sha512, text_key};

    /// The expected values come from `CPython` 3.12.14.
    #[test]
    fn matches_cpython() {
        for (key, expected) in [
            (vec![42], [2_746_317_213, 478_163_327]),
            (vec![0], [3_626_764_237, 1_654_615_998]),
            (vec![1, 1], [991_850_117, 2_151_679_444]),
            (
                text_key(b"kipferl".to_vec()),
                [1_058_762_540, 1_590_090_863],
            ),
            (text_key(Vec::new()), [4_124_137_760, 1_951_988_028]),
        ] {
            let mut twister = Twister::from_key(&key);
            assert_eq!([twister.bits(32), twister.bits(32)], expected, "{key:?}");
        }
        let digest = sha512(&[b'a'; 200]);
        assert_eq!(digest[..8], [75, 17, 69, 156, 51, 245, 42, 34]);
    }

    #[test]
    fn reaches_both_ends_of_a_range() {
        let mut twister = Twister::from_key(&[1]);
        let values: Vec<u64> = (0..200).map(|_| twister.up_to(2)).collect();
        assert!((0..=2).all(|value| values.contains(&value)));
        assert_eq!(twister.up_to(0), 0);
    }
}
