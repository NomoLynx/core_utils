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
}
