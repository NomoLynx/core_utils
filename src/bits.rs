use std::error::Error;
use std::fmt;

pub fn mask_low_u64(width: u32) -> u64 {
    if width == 0 {
        0
    } else if width >= 64 {
        u64::MAX
    } else {
        (1u64 << width) - 1
    }
}

pub fn mask_low_u32(width: u32) -> u32 {
    if width == 0 {
        0
    } else if width >= 32 {
        u32::MAX
    } else {
        (1u32 << width) - 1
    }
}

pub fn extract_u64(value: u64, offset: u32, width: u32) -> u64 {
    if offset >= 64 || width == 0 {
        return 0;
    }
    let available = 64 - offset;
    let width = width.min(available);
    (value >> offset) & mask_low_u64(width)
}

pub fn set_bits_u64(storage: u64, value: u64, offset: u32, width: u32) -> u64 {
    let mask = mask_low_u64(width);
    if offset >= 64 || mask == 0 {
        return storage;
    }
    if offset > 64 || width > 64 - offset {
        return storage;
    }
    let field_mask = mask << offset;
    (storage & !field_mask) | ((value & mask) << offset)
}

pub fn clear_bit_u64(value: u64, bit: u32) -> u64 {
    if bit >= 64 {
        value
    } else {
        value & !(1u64 << bit)
    }
}

pub fn extract_u32(value: u32, offset: u32, width: u32) -> u32 {
    if offset >= 32 || width == 0 {
        return 0;
    }
    let available = 32 - offset;
    let width = width.min(available);
    (value >> offset) & mask_low_u32(width)
}

pub fn set_bits_u32(storage: u32, value: u32, offset: u32, width: u32) -> u32 {
    let mask = mask_low_u32(width);
    if offset >= 32 || mask == 0 {
        return storage;
    }
    if width > 32 - offset {
        return storage;
    }
    let field_mask = mask << offset;
    (storage & !field_mask) | ((value & mask) << offset)
}

pub fn clear_bit_u32(value: u32, bit: u32) -> u32 {
    if bit >= 32 {
        value
    } else {
        value & !(1u32 << bit)
    }
}

pub fn set_bit_u32(value: u32, bit: u32) -> u32 {
    if bit >= 32 {
        value
    } else {
        value | (1u32 << bit)
    }
}

pub fn toggle_bit_u32(value: u32, bit: u32) -> u32 {
    if bit >= 32 {
        value
    } else {
        value ^ (1u32 << bit)
    }
}

pub fn set_bit_u64(value: u64, bit: u32) -> u64 {
    if bit >= 64 {
        value
    } else {
        value | (1u64 << bit)
    }
}

pub fn toggle_bit_u64(value: u64, bit: u32) -> u64 {
    if bit >= 64 {
        value
    } else {
        value ^ (1u64 << bit)
    }
}

#[derive(Debug)]
pub enum BitFieldError {
    OutOfBounds { attempted: usize, max: usize },
    InvalidRange { start: usize, end: usize },
    ValueTooLarge { value: u64, max: u64 },
}

impl fmt::Display for BitFieldError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            BitFieldError::OutOfBounds { attempted, max } => {
                write!(
                    f,
                    "Bit range is out of bounds: attempted {}, max {}",
                    attempted, max
                )
            }
            BitFieldError::InvalidRange { start, end } => {
                write!(
                    f,
                    "Invalid range: start {} must be less than or equal to end {}",
                    start, end
                )
            }
            BitFieldError::ValueTooLarge { value, max } => {
                write!(
                    f,
                    "Provided value {} exceeds the maximum allowed value {}",
                    value, max
                )
            }
        }
    }
}

impl Error for BitFieldError {}

pub struct BitField {
    data: Vec<u8>,
}

impl BitField {
    pub fn new(size_in_bytes: usize) -> Self {
        Self {
            data: vec![0; size_in_bytes],
        }
    }

    pub fn from_vec(data: Vec<u8>) -> Self {
        Self { data }
    }

    pub fn total_bits(&self) -> usize {
        self.data.len() * 8
    }

    pub fn set_bits(
        &mut self,
        start_bit: usize,
        end_bit: usize,
        value: u64,
    ) -> Result<(), BitFieldError> {
        if end_bit < start_bit {
            return Err(BitFieldError::InvalidRange {
                start: start_bit,
                end: end_bit,
            });
        }
        if end_bit >= self.total_bits() {
            return Err(BitFieldError::OutOfBounds {
                attempted: end_bit,
                max: self.total_bits() - 1,
            });
        }

        let num_bits = end_bit - start_bit + 1;
        if num_bits < 64 && value >= (1u64 << num_bits) {
            return Err(BitFieldError::ValueTooLarge {
                value,
                max: (1u64 << num_bits) - 1,
            });
        }

        for i in 0..num_bits {
            let bit_pos = start_bit + i;
            let byte_index = bit_pos / 8;
            let bit_in_byte = bit_pos % 8;

            let bit_to_set = (value >> i) & 1;

            if bit_to_set == 1 {
                self.data[byte_index] |= 1 << bit_in_byte;
            } else {
                self.data[byte_index] &= !(1 << bit_in_byte);
            }
        }

        Ok(())
    }

    pub fn get_bits(&self, start_bit: usize, end_bit: usize) -> Result<u64, BitFieldError> {
        if end_bit < start_bit {
            return Err(BitFieldError::InvalidRange {
                start: start_bit,
                end: end_bit,
            });
        }
        if end_bit >= self.total_bits() {
            return Err(BitFieldError::OutOfBounds {
                attempted: end_bit,
                max: self.total_bits() - 1,
            });
        }

        let num_bits = end_bit - start_bit + 1;
        if num_bits > 64 {
            return Err(BitFieldError::ValueTooLarge { value: 0, max: 0 });
        }

        let mut result: u64 = 0;

        for i in 0..num_bits {
            let bit_pos = start_bit + i;
            let byte_index = bit_pos / 8;
            let bit_in_byte = bit_pos % 8;

            let bit = (self.data[byte_index] >> bit_in_byte) & 1;

            result |= (bit as u64) << i;
        }

        Ok(result)
    }

    pub fn as_bytes(&self) -> &Vec<u8> {
        &self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_low_bits() {
        assert_eq!(mask_low_u64(0), 0);
        assert_eq!(mask_low_u64(12), 0xfff);
        assert_eq!(mask_low_u64(64), u64::MAX);
        assert_eq!(mask_low_u32(32), u32::MAX);
    }

    #[test]
    fn extracts_and_sets_fields() {
        assert_eq!(extract_u64(0xabcd_1234, 4, 8), 0x23);
        assert_eq!(extract_u32(0xabcd_1234, 8, 16), 0xcd12);
        assert_eq!(set_bits_u64(0, 0x34, 8, 8), 0x3400);
        assert_eq!(set_bits_u64(0xffff, 0, 4, 8), 0xf00f);
        assert_eq!(set_bits_u32(0, 0x34, 8, 8), 0x3400);
    }

    #[test]
    fn toggles_individual_bits() {
        assert_eq!(set_bit_u64(0, 3), 0b1000);
        assert_eq!(clear_bit_u64(0b1010, 1), 0b1000);
        assert_eq!(toggle_bit_u64(0b1010, 0), 0b1011);
    }

    #[test]
    fn test_set_and_get_bits() {
        let mut field = BitField::new(4);
        field.set_bits(12, 15, 10).unwrap();

        assert_eq!(field.get_bits(12, 15).unwrap(), 10);
        assert_eq!(field.get_bits(8, 11).unwrap(), 0);
        assert_eq!(field.get_bits(16, 19).unwrap(), 0);

        field.set_bits(4, 11, 202).unwrap();
        assert_eq!(field.get_bits(4, 11).unwrap(), 202);

        let bytes = field.as_bytes();
        assert_eq!(bytes[0], 0b10100000);
        assert_eq!(bytes[1], 0b10101100);
    }

    #[test]
    fn test_error_handling() {
        let mut field = BitField::new(2);

        assert!(matches!(
            field.set_bits(16, 18, 1),
            Err(BitFieldError::OutOfBounds { .. })
        ));
        assert!(matches!(
            field.get_bits(10, 9),
            Err(BitFieldError::InvalidRange { .. })
        ));
        assert!(matches!(
            field.set_bits(0, 3, 16),
            Err(BitFieldError::ValueTooLarge { .. })
        ));
    }
}
