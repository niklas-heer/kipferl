const STANDARD_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URLSAFE_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HexDecodeError {
    OddLength,
    InvalidDigit,
}

#[expect(
    clippy::indexing_slicing,
    reason = "Every alphabet index is formed from at most six bits, within the fixed 64-byte alphabet."
)]
pub(super) fn base64_encode(input: &[u8], urlsafe: bool) -> Vec<u8> {
    let alphabet = if urlsafe {
        URLSAFE_ALPHABET
    } else {
        STANDARD_ALPHABET
    };
    let mut output = Vec::with_capacity(input.len().div_ceil(3).saturating_mul(4));

    for chunk in input.chunks(3) {
        let Some((&first, _)) = chunk.split_first() else {
            continue;
        };
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);

        output.push(alphabet[usize::from(first >> 2)]);
        output.push(alphabet[usize::from(((first & 0x03) << 4) | (second >> 4))]);
        if chunk.len() > 1 {
            output.push(alphabet[usize::from(((second & 0x0f) << 2) | (third >> 6))]);
        } else {
            output.push(b'=');
        }
        if chunk.len() > 2 {
            output.push(alphabet[usize::from(third & 0x3f)]);
        } else {
            output.push(b'=');
        }
    }

    output
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Base64DecodeError {
    /// One character is left over, after this many characters in all.
    SingleCharacter(usize),
    Padding,
    /// The strict mode found this.
    Refused(&'static str),
}

impl std::fmt::Display for Base64DecodeError {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SingleCharacter(count) => write!(
                output,
                "Invalid base64-encoded string: number of data characters ({count}) cannot be 1 \
                 more than a multiple of 4"
            ),
            Self::Padding => output.write_str("Incorrect padding"),
            Self::Refused(reason) => output.write_str(reason),
        }
    }
}

/// Decode like `binascii.a2b_base64()`. Outside the strict mode this skips
/// characters that are not in the alphabet, and stops at the padding that ends
/// the data. The strict mode takes only what an encoder writes.
pub(super) fn base64_decode(input: &[u8], strict: bool) -> Result<Vec<u8>, Base64DecodeError> {
    let refuse = |reason| Err(Base64DecodeError::Refused(reason));
    if strict && input.first() == Some(&b'=') {
        return refuse("Leading padding not allowed");
    }
    let mut output = Vec::with_capacity(input.len().div_ceil(4).saturating_mul(3));
    let mut position = 0_u8;
    let mut left = 0_u8;
    let mut padding = 0_u8;
    let mut padded = false;
    for (at, byte) in input.iter().enumerate() {
        if *byte == b'=' {
            padded = true;
            if strict && position == 0 {
                return refuse("Excess padding not allowed");
            }
            if position >= 2 {
                padding = padding.saturating_add(1);
                if position.saturating_add(padding) >= 4 {
                    if strict && at.saturating_add(1) < input.len() {
                        return refuse("Excess data after padding");
                    }
                    return Ok(output);
                }
            }
            continue;
        }
        let Some(digit) = decode_digit(*byte) else {
            if strict {
                return refuse("Only base64 data is allowed");
            }
            continue;
        };
        if strict && padded {
            return refuse("Discontinuous padding not allowed");
        }
        padding = 0;
        (position, left) = match position {
            0 => (1, digit),
            1 => {
                output.push((left << 2) | (digit >> 4));
                (2, digit & 0x0f)
            }
            2 => {
                output.push((left << 4) | (digit >> 2));
                (3, digit & 0x03)
            }
            _ => {
                output.push((left << 6) | digit);
                (0, 0)
            }
        };
    }
    match position {
        0 => Ok(output),
        1 => Err(Base64DecodeError::SingleCharacter(
            (output.len() / 3).saturating_mul(4).saturating_add(1),
        )),
        _ => Err(Base64DecodeError::Padding),
    }
}

#[expect(
    clippy::arithmetic_side_effects,
    reason = "Match arms restrict ASCII inputs before subtracting their range start; resulting values are at most 61."
)]
const fn decode_digit(value: u8) -> Option<u8> {
    match value {
        b'A'..=b'Z' => Some(value - b'A'),
        b'a'..=b'z' => Some(value - b'a' + 26),
        b'0'..=b'9' => Some(value - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

#[expect(
    clippy::indexing_slicing,
    reason = "Both lookup indices are four-bit nibbles, within the fixed 16-byte hex alphabet."
)]
pub(super) fn hex_encode(input: &[u8]) -> Vec<u8> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = Vec::with_capacity(input.len().saturating_mul(2));
    for byte in input {
        output.push(HEX[usize::from(byte >> 4)]);
        output.push(HEX[usize::from(byte & 0x0f)]);
    }
    output
}

pub(super) fn hex_decode(input: &[u8]) -> Result<Vec<u8>, HexDecodeError> {
    if !input.len().is_multiple_of(2) {
        return Err(HexDecodeError::OddLength);
    }
    let mut output = Vec::with_capacity(input.len() / 2);
    for pair in input.chunks_exact(2) {
        let [high_byte, low_byte] = pair else {
            return Err(HexDecodeError::OddLength);
        };
        let high = hex_digit(*high_byte).ok_or(HexDecodeError::InvalidDigit)?;
        let low = hex_digit(*low_byte).ok_or(HexDecodeError::InvalidDigit)?;
        output.push((high << 4) | low);
    }
    Ok(output)
}

fn hex_digit(value: u8) -> Option<u8> {
    u8::try_from(char::from(value).to_digit(16)?).ok()
}

/// Continue the checksum `value`, which is 0 at the start.
pub(super) fn crc32(input: &[u8], value: u32) -> u32 {
    let mut checksum = !value;
    for byte in input {
        checksum ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = 0_u32.wrapping_sub(checksum & 1);
            checksum = (checksum >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !checksum
}

#[cfg(test)]
mod tests {
    use super::{
        Base64DecodeError, HexDecodeError, base64_decode, base64_encode, crc32, hex_decode,
        hex_encode,
    };

    #[test]
    fn base64_vectors_match_zig() {
        for (input, encoded) in [
            (&b""[..], &b""[..]),
            (&b"f"[..], &b"Zg=="[..]),
            (&b"fo"[..], &b"Zm8="[..]),
            (&b"foo"[..], &b"Zm9v"[..]),
            (&b"foobar"[..], &b"Zm9vYmFy"[..]),
            (&b"\xfb\xfc"[..], &b"+/w="[..]),
        ] {
            assert_eq!(base64_encode(input, false), encoded);
            assert_eq!(base64_decode(encoded, false), Ok(input.to_vec()));
            assert_eq!(base64_decode(encoded, true), Ok(input.to_vec()));
        }
        assert_eq!(base64_encode(b"\xfb\xfc", true), b"-_w=");
    }

    #[test]
    fn base64_decoder_is_as_lenient_as_cpython() {
        for (value, expected) in [
            (&b"YR=="[..], &b"a"[..]),
            (&b"YQ==="[..], &b"a"[..]),
            (&b"YWJj="[..], &b"abc"[..]),
            (&b"===="[..], &b""[..]),
            (&b" YQ=="[..], &b"a"[..]),
            (&b"YQ==\n"[..], &b"a"[..]),
            (&b"YW\nJ!j"[..], &b"abc"[..]),
            (&b"YQ==YQ=="[..], &b"a"[..]),
        ] {
            assert_eq!(base64_decode(value, false), Ok(expected.to_vec()));
        }
        for value in [
            &b"=YQ=="[..],
            &b"YQ==\n"[..],
            &b"YWJj="[..],
            &b"YQ=="[..3],
            &b"YW\nJj"[..],
            &b"YQ=Q"[..],
            &b"YQ==YQ=="[..],
        ] {
            assert!(base64_decode(value, true).is_err());
        }
        for value in [&b"abc"[..], &b"YQ="[..], &b"YQ"[..]] {
            assert_eq!(base64_decode(value, false), Err(Base64DecodeError::Padding));
        }
        assert_eq!(
            base64_decode(b"YWJjY", false),
            Err(Base64DecodeError::SingleCharacter(5))
        );
    }

    #[test]
    fn all_bytes_roundtrip() {
        let input: Vec<u8> = (0..=255).collect();
        let encoded = base64_encode(&input, false);
        for strict in [false, true] {
            assert_eq!(base64_decode(&encoded, strict), Ok(input.clone()));
        }
    }

    #[test]
    fn hex_and_crc_vectors_match_zig() {
        assert_eq!(hex_encode(b"\x00\xde\xad\xbe\xef\xff"), b"00deadbeefff");
        assert_eq!(hex_decode(b"DeAdBeEf"), Ok(vec![0xde, 0xad, 0xbe, 0xef]));
        assert_eq!(hex_decode(b"a"), Err(HexDecodeError::OddLength));
        assert_eq!(hex_decode(b"gg"), Err(HexDecodeError::InvalidDigit));
        assert_eq!(crc32(b"", 0), 0);
        assert_eq!(crc32(b"123456789", 0), 3_421_780_262);
        assert_eq!(crc32(&(0..=255).collect::<Vec<_>>(), 0), 688_229_491);
        assert_eq!(crc32(b"6789", crc32(b"12345", 0)), 3_421_780_262);
    }
}
