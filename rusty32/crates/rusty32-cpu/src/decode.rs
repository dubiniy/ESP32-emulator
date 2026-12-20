use rusty32_memory::MemoryAccess;
use std::fmt;

// --------------------------------------------------
// INSTRUCTION WIDTH
// --------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstructionWidth {
    Bits16,
    Bits24,
}

impl InstructionWidth {
    pub fn bytes(self) -> usize {
        match self {
            Self::Bits16 => 2,
            Self::Bits24 => 3,
        }
    }
}

// --------------------------------------------------
// DECODED INSTRUCTION
// --------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodedInstruction {
    pub pc: u32,
    pub raw: u32,
    pub width: InstructionWidth,
    pub op0: u8,
}

impl DecodedInstruction {
    pub fn length(&self) -> usize {
        self.width.bytes()
    }

    pub fn next_pc(&self) -> Option<u32> {
        self.pc.checked_add(self.length() as u32)
    }

    pub fn bytes(&self) -> Vec<u8> {
        (0..self.length())
            .map(|index| (self.raw >> (index * 8)) as u8)
            .collect()
    }
}

// --------------------------------------------------
// DECODER ERRORS
// --------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    TruncatedInstruction { expected: usize, actual: usize },
    ReservedOpcode { op0: u8 },
    AddressOverflow,
    Memory(String),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TruncatedInstruction { expected, actual } => {
                write!(
                    f,
                    "Truncated instruction: expected {} bytes, got {}",
                    expected, actual
                )
            }

            Self::ReservedOpcode { op0 } => {
                write!(f, "Reserved Xtensa op0: {:#X}", op0)
            }

            Self::AddressOverflow => {
                write!(f, "Instruction address overflow")
            }

            Self::Memory(message) => {
                write!(f, "Instruction fetch failed: {}", message)
            }
        }
    }
}

impl std::error::Error for DecodeError {}

// --------------------------------------------------
// INSTRUCTION DECODER
// --------------------------------------------------

pub struct InstructionDecoder;

impl InstructionDecoder {
    pub fn new() -> Self {
        Self
    }

    // Determine instruction width from the first byte.
    pub fn instruction_width(first_byte: u8) -> Result<InstructionWidth, DecodeError> {
        let op0 = first_byte & 0x0F;

        match op0 {
            0..=7 => Ok(InstructionWidth::Bits24),
            8..=13 => Ok(InstructionWidth::Bits16),
            14..=15 => Err(DecodeError::ReservedOpcode { op0 }),
            _ => unreachable!(),
        }
    }

    // Decode an instruction from a byte slice.
    pub fn decode(&self, pc: u32, bytes: &[u8]) -> Result<DecodedInstruction, DecodeError> {
        let first_byte = *bytes.first().ok_or(DecodeError::TruncatedInstruction {
            expected: 1,
            actual: 0,
        })?;

        let width = Self::instruction_width(first_byte)?;
        let length = width.bytes();

        if bytes.len() < length {
            return Err(DecodeError::TruncatedInstruction {
                expected: length,
                actual: bytes.len(),
            });
        }

        let raw = match width {
            InstructionWidth::Bits16 => u16::from_le_bytes([bytes[0], bytes[1]]) as u32,

            InstructionWidth::Bits24 => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0]),
        };

        Ok(DecodedInstruction {
            pc,
            raw,
            width,
            op0: first_byte & 0x0F,
        })
    }

    // Fetch and decode directly from emulated memory.
    pub fn fetch(
        &self,
        pc: u32,
        memory: &dyn MemoryAccess,
    ) -> Result<DecodedInstruction, DecodeError> {
        let first_byte = memory
            .read_u8(pc)
            .map_err(|error| DecodeError::Memory(error.to_string()))?;

        let width = Self::instruction_width(first_byte)?;
        let length = width.bytes();

        let mut bytes = Vec::with_capacity(length);
        bytes.push(first_byte);

        for offset in 1..length {
            let address = pc
                .checked_add(offset as u32)
                .ok_or(DecodeError::AddressOverflow)?;

            let byte = memory
                .read_u8(address)
                .map_err(|error| DecodeError::Memory(error.to_string()))?;

            bytes.push(byte);
        }

        self.decode(pc, &bytes)
    }
}

impl Default for InstructionDecoder {
    fn default() -> Self {
        Self::new()
    }
}

// --------------------------------------------------
// TESTS
// --------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use rusty32_memory::{MemoryBus, MemoryRegion, MemoryType};

    #[test]
    fn test_16_bit_instruction() {
        let decoder = InstructionDecoder::new();

        let instruction = decoder.decode(0x40000000, &[0x08, 0x00]).unwrap();

        assert_eq!(instruction.width, InstructionWidth::Bits16);
        assert_eq!(instruction.length(), 2);
        assert_eq!(instruction.next_pc(), Some(0x40000002));
    }

    #[test]
    fn test_24_bit_instruction() {
        let decoder = InstructionDecoder::new();

        let instruction = decoder.decode(0x40000000, &[0x00, 0x00, 0x00]).unwrap();

        assert_eq!(instruction.width, InstructionWidth::Bits24);
        assert_eq!(instruction.length(), 3);
        assert_eq!(instruction.next_pc(), Some(0x40000003));
    }

    #[test]
    fn test_reserved_opcode() {
        let decoder = InstructionDecoder::new();

        let result = decoder.decode(0x40000000, &[0x0E, 0x00]);

        assert_eq!(result, Err(DecodeError::ReservedOpcode { op0: 14 }));
    }

    #[test]
    fn test_truncated_instruction() {
        let decoder = InstructionDecoder::new();

        let result = decoder.decode(0x40000000, &[0x00, 0x00]);

        assert_eq!(
            result,
            Err(DecodeError::TruncatedInstruction {
                expected: 3,
                actual: 2,
            })
        );
    }

    #[test]
    fn test_instruction_bytes() {
        let decoder = InstructionDecoder::new();

        let instruction = decoder.decode(0x40000000, &[0x08, 0x12]).unwrap();

        assert_eq!(instruction.bytes(), vec![0x08, 0x12]);
    }

    #[test]
    fn test_fetch_from_memory() {
        let mut memory = MemoryBus::new();

        let region = MemoryRegion::new("Instruction RAM", 0x40000000, 4096, MemoryType::Ram);

        memory.map_region(region).unwrap();

        memory.write_bytes(0x40000000, &[0x08, 0x00]).unwrap();

        let decoder = InstructionDecoder::new();

        let instruction = decoder.fetch(0x40000000, &memory).unwrap();

        assert_eq!(instruction.length(), 2);
        assert_eq!(instruction.pc, 0x40000000);
    }

    #[test]
    fn test_fetch_unmapped_memory() {
        let memory = MemoryBus::new();
        let decoder = InstructionDecoder::new();

        let result = decoder.fetch(0x40000000, &memory);

        assert!(matches!(result, Err(DecodeError::Memory(_))));
    }
}
