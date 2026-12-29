use std::fmt::{LowerHex, UpperHex};

/// Converts bytes to a compact lowercase hexadecimal string.
pub fn bytes_to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;

    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Converts bytes to lowercase hexadecimal, with spaces between bytes and
/// at most `bytes_per_line` bytes on each line.
pub fn bytes_to_hex_lines(bytes: &[u8], bytes_per_line: usize) -> String {
    if bytes_per_line == 0 {
        return bytes_to_hex(bytes);
    }

    use std::fmt::Write;

    let mut hex = String::with_capacity(bytes.len() * 3);
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            if index % bytes_per_line == 0 {
                hex.push('\n');
            } else {
                hex.push(' ');
            }
        }
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Converts hexadecimal text back to bytes.
///
/// Whitespace and separator characters are ignored. Non-hexadecimal
/// characters other than whitespace are rejected.
pub fn hex_to_bytes(hex: &str) -> Result<Vec<u8>, &'static str> {
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    let mut digits = [0u8; 2];
    let mut digit_count = 0;

    for ch in hex.chars() {
        if ch.is_ascii_whitespace() || matches!(ch, ':' | '-' | ',') {
            continue;
        }

        if let Some(digit) = ch.to_digit(16).filter(|_| ch.is_ascii_hexdigit()) {
            digits[digit_count] = digit as u8;
            digit_count += 1;

            if digit_count == 2 {
                bytes.push((digits[0] << 4) | digits[1]);
                digit_count = 0;
            }
        } else {
            return Err("Invalid hex digit");
        }
    }

    if digit_count != 0 {
        return Err("Odd number of hex digits");
    }

    Ok(bytes)
}

/// Formats an integer as a hexadecimal string with an optional minimum width.
/// The returned string includes the `0x` prefix.
pub fn format_hex<T>(value: T, width: usize, uppercase: bool) -> String
where
    T: LowerHex + UpperHex,
{
    if uppercase {
        format!("0x{value:0width$X}")
    } else {
        format!("0x{value:0width$x}")
    }
}

/// Sign-extends an unsigned value of `width` bits and returns it in `u64`.
///
/// Widths greater than or equal to 64 return the original value.
pub fn sign_extend(value: u64, width: u32) -> u64 {
    if width == 0 {
        return 0;
    }
    if width >= 64 {
        return value;
    }

    let mask = (1u64 << width) - 1;
    let value = value & mask;
    let sign_bit = 1u64 << (width - 1);
    if value & sign_bit != 0 {
        value | !mask
    } else {
        value
    }
}

/// Sign-extends an unsigned value of `width` bits and returns it as `i64`.
pub fn sign_extend_i64(value: u64, width: u32) -> i64 {
    sign_extend(value, width) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_compact_lowercase_hex() {
        assert_eq!(bytes_to_hex(&[0x00, 0x0a, 0xff]), "000aff");
    }

    #[test]
    fn encodes_fixed_width_lines() {
        assert_eq!(
            bytes_to_hex_lines(&[0x00, 0x01, 0x02, 0x03], 2),
            "00 01\n02 03"
        );
    }

    #[test]
    fn decodes_separated_hex() {
        assert_eq!(
            hex_to_bytes("00 0A\nff").unwrap(),
            vec![0x00, 0x0a, 0xff]
        );
    }

    #[test]
    fn rejects_invalid_and_odd_hex() {
        assert_eq!(hex_to_bytes("0z"), Err("Invalid hex digit"));
        assert_eq!(hex_to_bytes("abc"), Err("Odd number of hex digits"));
    }

    #[test]
    fn formats_padded_hex() {
        assert_eq!(format_hex(0x123u32, 8, false), "0x00000123");
        assert_eq!(format_hex(0xabu8, 4, true), "0x00AB");
    }

    #[test]
    fn sign_extends_arbitrary_widths() {
        assert_eq!(sign_extend(0x800u64, 12), 0xffff_ffff_ffff_f800);
        assert_eq!(sign_extend_i64(0x800u64, 12), -2048);
        assert_eq!(sign_extend_i64(0x7ffu64, 12), 2047);
        assert_eq!(sign_extend(0x8000_0000u64, 32), 0xffff_ffff_8000_0000);
        assert_eq!(sign_extend(0x1234u64, 32), 0x1234);
    }
}
