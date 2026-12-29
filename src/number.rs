use crate::core_utils_error::CoreUtilsError;

/// Aligns an unsigned value up to a power-of-two alignment.
///
/// Returns `None` when the alignment is zero or not a power of two, or when
/// the aligned value would overflow `u64`.
pub fn align_up(value: u64, alignment: u64) -> Option<u64> {
    if alignment == 0 || !alignment.is_power_of_two() {
        return None;
    }
    value.checked_add(alignment - 1)
        .map(|value| value & !(alignment - 1))
}

/// Aligns a `usize` value up to a power-of-two alignment.
pub fn align_up_usize(value: usize, alignment: usize) -> Option<usize> {
    if alignment == 0 || !alignment.is_power_of_two() {
        return None;
    }
    value.checked_add(alignment - 1)
        .map(|value| value & !(alignment - 1))
}

/// Aligns a signed value up to a positive power-of-two alignment.
pub fn align_up_i32(value: i32, alignment: i32) -> Option<i32> {
    if alignment <= 1 {
        return if alignment == 1 { Some(value) } else { None };
    }
    if alignment & (alignment - 1) != 0 {
        return None;
    }
    i64::from(value)
        .checked_add(i64::from(alignment - 1))
        .and_then(|value| i32::try_from((value / i64::from(alignment)) * i64::from(alignment)).ok())
}

/// Aligns a byte range `[address, address + size)` to a power-of-two boundary.
///
/// The result is `(aligned_base, aligned_end)` where the end is exclusive.
pub fn align_range(address: u64, size: u64, alignment: u64) -> Option<(u64, u64)> {
    if alignment == 0 || !alignment.is_power_of_two() {
        return None;
    }
    let end = address.checked_add(size)?;
    let aligned_base = address & !(alignment - 1);
    let aligned_end = align_up(end, alignment)?;
    Some((aligned_base, aligned_end))
}

pub fn sign<T: PartialOrd + From<i8>>(x: T) -> T {
    if x < T::from(0) {
        T::from(-1)
    } else if x > T::from(0) {
        T::from(1)
    } else {
        T::from(0)
    }
}

pub fn round_up_to_16(x: usize) -> usize {
    (x + 15) & !15
}

pub fn u8_array_to_u32(data: &[u8]) -> Result<u32, &'static str> {
    if data.len() != 4 {
        return Err("Input slice must have exactly 4 elements");
    }

    let result = ((data[0] as u32) << 24)
        | ((data[1] as u32) << 16)
        | ((data[2] as u32) << 8)
        | (data[3] as u32);

    Ok(result)
}

pub fn u8_array_to_u32_little_endian(data: &[u8]) -> Result<u32, &'static str> {
    if data.len() != 4 {
        return Err("Input slice must have exactly 4 elements");
    }

    let result = ((data[0] as u32) << 0)
        | ((data[1] as u32) << 8)
        | ((data[2] as u32) << 16)
        | ((data[3] as u32) << 24);

    Ok(result)
}

/// check if a signed integer can fit in i32 or u32
pub fn can_fits_in_32bit(x: i64) -> bool {
    can_fits_in_32i(x) || can_fits_in_32u(x)
}

pub fn can_fits_in_32i(x: i64) -> bool {
    x >= i32::MIN as i64 && x <= i32::MAX as i64
}

pub fn can_fits_in_32u(x: i64) -> bool {
    x >= u32::MIN as i64 && x <= u32::MAX as i64
}

pub fn u32_to_base26(mut number: u32) -> String {
    if number == 0 {
        return "A".to_string();
    }

    let mut result = String::new();

    while number > 0 {
        let remainder = (number % 26) as u8;
        let ch = (b'A' + remainder) as char;
        result.push(ch);
        number /= 26;
    }

    result.chars().rev().collect()
}

macro_rules! parse_unsigned_from_str {
    ($imm:expr, $unsigned:ty, $signed:ty) => {{
        let imm = $imm.trim().replace("_", "");
        if imm.starts_with("0x") {
            let hex_trimmed = imm.trim_start_matches("0x");
            let i = <$unsigned>::from_str_radix(hex_trimmed, 16).map_err(|_| {
                CoreUtilsError::ConversionError(format!(
                    "cannot convert imm {imm} to {}",
                    stringify!($unsigned)
                ))
            })?;
            Ok(i)
        } else if imm.starts_with("0b") {
            let bin_trimmed = imm.trim_start_matches("0b");
            let i = <$unsigned>::from_str_radix(bin_trimmed, 2).map_err(|_| {
                CoreUtilsError::ConversionError(format!(
                    "cannot convert imm {imm} to {}",
                    stringify!($unsigned)
                ))
            })?;
            Ok(i)
        } else if imm.starts_with("0o") {
            let oct_trimmed = imm.trim_start_matches("0o");
            let i = <$unsigned>::from_str_radix(oct_trimmed, 8).map_err(|_| {
                CoreUtilsError::ConversionError(format!(
                    "cannot convert imm {imm} to {}",
                    stringify!($unsigned)
                ))
            })?;
            Ok(i)
        } else if imm.starts_with("-") {
            let i = <$signed>::from_str_radix(&imm, 10).map_err(|_| {
                CoreUtilsError::ConversionError(format!(
                    "cannot convert imm {imm} to {} then to {}",
                    stringify!($signed),
                    stringify!($unsigned)
                ))
            })?;
            Ok(i as $unsigned)
        } else if imm.starts_with("'") && imm.ends_with("'") && imm.len() == 3 {
            // convert char to unsigned
            let chars: Vec<char> = imm.chars().collect();
            Ok(chars[1] as $unsigned)
        } else {
            let i = <$unsigned>::from_str_radix(&imm, 10).map_err(|_| {
                CoreUtilsError::ConversionError(format!(
                    "cannot convert imm {imm} to {}",
                    stringify!($unsigned)
                ))
            })?;
            Ok(i)
        }
    }};
}

macro_rules! parse_signed_from_str {
    ($imm:expr, $signed:ty) => {{
        let imm = $imm.trim().replace("_", "");
        if imm.starts_with("0x") {
            let hex_trimmed = imm.trim_start_matches("0x");
            let i = <$signed>::from_str_radix(hex_trimmed, 16).map_err(|_| {
                CoreUtilsError::ConversionError(format!(
                    "cannot convert imm {imm} to {}",
                    stringify!($signed)
                ))
            })?;
            Ok(i)
        } else if imm.starts_with("0b") {
            let bin_trimmed = imm.trim_start_matches("0b");
            let i = <$signed>::from_str_radix(bin_trimmed, 2).map_err(|_| {
                CoreUtilsError::ConversionError(format!(
                    "cannot convert imm {imm} to {}",
                    stringify!($signed)
                ))
            })?;
            Ok(i)
        } else if imm.starts_with("0o") {
            let oct_trimmed = imm.trim_start_matches("0o");
            let i = <$signed>::from_str_radix(oct_trimmed, 8).map_err(|_| {
                CoreUtilsError::ConversionError(format!(
                    "cannot convert imm {imm} to {}",
                    stringify!($signed)
                ))
            })?;
            Ok(i)
        } else {
            let i = <$signed>::from_str_radix(&imm, 10).map_err(|_| {
                CoreUtilsError::ConversionError(format!(
                    "cannot convert imm {imm} to {}",
                    stringify!($signed)
                ))
            })?;
            Ok(i)
        }
    }};
}

pub fn get_u64_from_str(imm: &str) -> Result<u64, CoreUtilsError> {
    parse_unsigned_from_str!(imm, u64, i64)
}

pub fn get_i64_from_str(imm: &str) -> Result<i64, CoreUtilsError> {
    get_u64_from_str(imm).map(|u| u as i64)
}

pub fn get_u32_from_str(imm: &str) -> Result<u32, CoreUtilsError> {
    parse_unsigned_from_str!(imm, u32, i32)
}

pub fn get_i16_from_str(imm: &str) -> Result<i16, CoreUtilsError> {
    parse_signed_from_str!(imm, i16)
}

pub fn get_i32_from_str(imm: &str) -> Result<i32, CoreUtilsError> {
    parse_signed_from_str!(imm, i32)
}

pub fn get_u16_from_str(imm: &str) -> Result<u16, CoreUtilsError> {
    parse_unsigned_from_str!(imm, u16, i16)
}

pub fn get_u8_from_str(imm: &str) -> Result<u8, CoreUtilsError> {
    parse_unsigned_from_str!(imm, u8, i8)
}

pub fn get_i128_from_str(imm: &str) -> Result<i128, CoreUtilsError> {
    parse_signed_from_str!(imm, i128)
}

pub fn get_f32_from_str(imm: &str) -> Result<f32, CoreUtilsError> {
    let imm = imm.replace("_", "");
    imm.parse::<f32>()
        .map_err(|_| CoreUtilsError::ConversionError(format!("cannot convert imm {imm} to f32")))
}

pub fn get_f64_from_str(imm: &str) -> Result<f64, CoreUtilsError> {
    let imm = imm.replace("_", "");
    imm.parse::<f64>()
        .map_err(|_| CoreUtilsError::ConversionError(format!("cannot convert imm {imm} to f64")))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberFormatError {
    InvalidGroupingSize(usize),
}

impl std::fmt::Display for NumberFormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidGroupingSize(size) => {
                write!(f, "Invalid grouping size: {size}. Expected 3..=9.")
            }
        }
    }
}

impl std::error::Error for NumberFormatError {}

pub fn format_number_with_commas<T>(
    value: T,
    max_fraction_digits: usize,
) -> Result<String, NumberFormatError>
where
    T: Into<f64>,
{
    format_number_with_grouping(value, max_fraction_digits, 3)
}

pub fn format_number_with_grouping<T>(
    value: T,
    max_fraction_digits: usize,
    grouping_size: usize,
) -> Result<String, NumberFormatError>
where
    T: Into<f64>,
{
    if !(3..10).contains(&grouping_size) {
        return Err(NumberFormatError::InvalidGroupingSize(grouping_size));
    }

    let number = value.into();

    if !number.is_finite() {
        return Ok(number.to_string());
    }

    let sign = if number.is_sign_negative() { "-" } else { "" };
    let abs = number.abs();

    // Round to the requested precision, then trim trailing zeros to keep at most X digits.
    let fixed = format!("{abs:.max_fraction_digits$}");
    let mut parts = fixed.splitn(2, '.');
    let integer_part = parts.next().unwrap_or("0");
    let fractional_part = parts.next().unwrap_or("");

    let grouped_integer = add_grouping(integer_part, grouping_size);
    let trimmed_fraction = fractional_part.trim_end_matches('0');

    if trimmed_fraction.is_empty() {
        Ok(format!("{sign}{grouped_integer}"))
    } else {
        Ok(format!("{sign}{grouped_integer}.{trimmed_fraction}"))
    }
}

fn add_grouping(int_part: &str, grouping_size: usize) -> String {
    let mut result = String::with_capacity(int_part.len() + (int_part.len() / grouping_size));

    for (index, ch) in int_part.chars().rev().enumerate() {
        if index > 0 && index % grouping_size == 0 {
            result.push(',');
        }
        result.push(ch);
    }

    result.chars().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_unsigned_values() {
        assert_eq!(align_up(0, 16), Some(0));
        assert_eq!(align_up(1, 16), Some(16));
        assert_eq!(align_up(16, 16), Some(16));
        assert_eq!(align_up(17, 16), Some(32));
        assert_eq!(align_up(1, 0), None);
        assert_eq!(align_up(1, 3), None);
        assert_eq!(align_up(u64::MAX - 1, 16), None);
    }

    #[test]
    fn aligns_ranges() {
        assert_eq!(align_range(0x1001, 1, 0x1000), Some((0x1000, 0x2000)));
        assert_eq!(align_range(0x2000, 0, 0x1000), Some((0x2000, 0x2000)));
        assert_eq!(align_range(0xffff_ffff_ffff_f000, 0x1001, 0x1000), None);
    }

    #[test]
    fn parses_floats() {
        assert_eq!(get_f32_from_str("3.5").unwrap(), 3.5_f32);
        assert_eq!(get_f64_from_str("2.25").unwrap(), 2.25_f64);
        assert_eq!(get_f32_from_str("1_000.5").unwrap(), 1000.5_f32);
        assert!(get_f32_from_str("not-a-number").is_err());
        assert_eq!(get_f64_from_str("1.0005e3").unwrap(), 1000.5_f64);
    }
}
