use crate::decode::{DecodedInstruction, InstructionWidth};
use crate::state::CpuState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Add {
        destination: usize,
        source_a: usize,
        source_b: usize,
    },
    Sub {
        destination: usize,
        source_a: usize,
        source_b: usize,
    },
    Mul {
        destination: usize,
        source_a: usize,
        source_b: usize,
    },
    And {
        destination: usize,
        source_a: usize,
        source_b: usize,
    },
    Or {
        destination: usize,
        source_a: usize,
        source_b: usize,
    },
    Xor {
        destination: usize,
        source_a: usize,
        source_b: usize,
    },
    Not {
        destination: usize,
        source: usize,
    },
    Equal {
        destination: usize,
        source_a: usize,
        source_b: usize,
    },
    LessThan {
        destination: usize,
        source_a: usize,
        source_b: usize,
    },
    GreaterThan {
        destination: usize,
        source_a: usize,
        source_b: usize,
    },
    Nop,
    Call {
        window_increment: u8,
        target: u32,
    },
    Entry {
        stack_register: usize,
        frame_size: u32,
    },
    Retw,
    Jump {
        target: u32,
    },
    BranchZero {
        register: usize,
        target: u32,
    },
    BranchNonZero {
        register: usize,
        target: u32,
    },
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutionError {
    InvalidInstruction,
    InvalidRegister,
    AddressOverflow,
}

pub struct Executor;

impl Executor {
    pub fn new() -> Self {
        Self
    }

    pub fn decode(&self, instruction: &DecodedInstruction) -> Result<Operation, ExecutionError> {
        if instruction.width != InstructionWidth::Bits24 {
            return Ok(Operation::Unsupported);
        }

        let raw = instruction.raw & 0x00FF_FFFF;
        let op0 = raw & 0x0F;

        // CALL4, CALL8, CALL12.
        //
        // Bits 3..0  = 0101
        // Bits 5..4  = window increment
        // Bits 23..6 = signed PC-relative offset
        if op0 == 5 {
            let increment = ((raw >> 4) & 0x03) as u8;

            if !(1..=3).contains(&increment) {
                return Ok(Operation::Unsupported);
            }

            let encoded_offset = ((raw >> 6) & 0x3FFFF) as i32;

            let offset = if encoded_offset & 0x20000 != 0 {
                encoded_offset | !0x3FFFF
            } else {
                encoded_offset
            };

            let target_word = (instruction.pc >> 2)
                .wrapping_add(offset as u32)
                .wrapping_add(1);

            let target = target_word << 2;

            return Ok(Operation::Call {
                window_increment: increment,
                target,
            });
        }

        // ENTRY as, imm12
        //
        // Low byte = 0x36
        // Bits 11..8 = stack register
        // Bits 23..12 = frame size in units of 8 bytes
        if (raw & 0xFF) == 0x36 {
            let stack_register = ((raw >> 8) & 0x0F) as usize;
            let frame_units = (raw >> 12) & 0x0FFF;

            if stack_register > 3 {
                return Ok(Operation::Unsupported);
            }

            return Ok(Operation::Entry {
                stack_register,
                frame_size: frame_units << 3,
            });
        }

        // RETW
        if raw == 0x000090 {
            return Ok(Operation::Retw);
        }

        // Existing ADD instruction.
        let op1 = (raw >> 16) & 0x0F;
        let op2 = (raw >> 20) & 0x0F;

        let destination = ((raw >> 12) & 0x0F) as usize;
        let source_a = ((raw >> 8) & 0x0F) as usize;
        let source_b = ((raw >> 4) & 0x0F) as usize;

        if op0 == 0 && op1 == 0 && op2 == 8 {
            return Ok(Operation::Add {
                destination,
                source_a,
                source_b,
            });
        }

        // Rusty32 demonstration arithmetic/logical instruction family.
        // The low nibble selects the operation; register fields are shared:
        // destination = bits 15..12, source A = bits 11..8,
        // source B = bits 7..4. NOT uses source A only.
        let operation_destination = ((raw >> 12) & 0x0F) as usize;
        let operation_source_a = ((raw >> 8) & 0x0F) as usize;
        let operation_source_b = ((raw >> 4) & 0x0F) as usize;

        let binary_operation = match op0 {
            1 => Some(0),             // SUB
            2 => Some(1),             // MUL
            3 => Some(2),             // AND
            4 => Some(3),             // OR
            6 if op1 == 0 => Some(4), // XOR
            6 if op1 == 1 => Some(5), // EQ
            6 if op1 == 2 => Some(6), // signed LT
            6 if op1 == 3 => Some(7), // signed GT
            _ => None,
        };

        if let Some(kind) = binary_operation {
            let operation = match kind {
                0 => Operation::Sub {
                    destination: operation_destination,
                    source_a: operation_source_a,
                    source_b: operation_source_b,
                },
                1 => Operation::Mul {
                    destination: operation_destination,
                    source_a: operation_source_a,
                    source_b: operation_source_b,
                },
                2 => Operation::And {
                    destination: operation_destination,
                    source_a: operation_source_a,
                    source_b: operation_source_b,
                },
                3 => Operation::Or {
                    destination: operation_destination,
                    source_a: operation_source_a,
                    source_b: operation_source_b,
                },
                4 => Operation::Xor {
                    destination: operation_destination,
                    source_a: operation_source_a,
                    source_b: operation_source_b,
                },
                5 => Operation::Equal {
                    destination: operation_destination,
                    source_a: operation_source_a,
                    source_b: operation_source_b,
                },
                6 => Operation::LessThan {
                    destination: operation_destination,
                    source_a: operation_source_a,
                    source_b: operation_source_b,
                },
                _ => Operation::GreaterThan {
                    destination: operation_destination,
                    source_a: operation_source_a,
                    source_b: operation_source_b,
                },
            };
            return Ok(operation);
        }

        // NOT: op0 = 6, op1 = 4. Keeping op0 below 8
        // ensures the instruction remains 24-bit in our decoder.
        if op0 == 6 && op1 == 4 {
            return Ok(Operation::Not {
                destination: operation_destination,
                source: operation_source_a,
            });
        }

        // Existing NOP instruction.
        let r = (raw >> 12) & 0x0F;
        let s = (raw >> 8) & 0x0F;
        let t = (raw >> 4) & 0x0F;

        if op0 == 0 && op1 == 0 && op2 == 0 && r == 2 && s == 0 && t == 15 {
            return Ok(Operation::Nop);
        }

        // Rusty32 demonstration branch instructions.
        // op0 = 7
        // sub-op 0 = JUMP
        // sub-op 1 = BEQZ
        // sub-op 2 = BNEZ

        if op0 == 7 {
            let sub_op = (raw >> 4) & 0x03;

            if sub_op == 0 {
                let encoded = ((raw >> 6) & 0x3FFFF) as i32;
                let offset = if encoded & 0x20000 != 0 {
                    encoded | !0x3FFFF
                } else {
                    encoded
                };

                let target = instruction.pc as i64 + instruction.length() as i64 + offset as i64;

                if !(0..=u32::MAX as i64).contains(&target) {
                    return Err(ExecutionError::AddressOverflow);
                }

                return Ok(Operation::Jump {
                    target: target as u32,
                });
            }

            if sub_op == 1 || sub_op == 2 {
                let register = ((raw >> 6) & 0x0F) as usize;
                let encoded = ((raw >> 10) & 0x3FFF) as i32;

                let offset = if encoded & 0x2000 != 0 {
                    encoded | !0x3FFF
                } else {
                    encoded
                };

                let target = instruction.pc as i64 + instruction.length() as i64 + offset as i64;

                if !(0..=u32::MAX as i64).contains(&target) {
                    return Err(ExecutionError::AddressOverflow);
                }

                return if sub_op == 1 {
                    Ok(Operation::BranchZero {
                        register,
                        target: target as u32,
                    })
                } else {
                    Ok(Operation::BranchNonZero {
                        register,
                        target: target as u32,
                    })
                };
            }
        }

        Ok(Operation::Unsupported)
    }

    pub fn execute(
        &self,
        state: &mut CpuState,
        instruction: &DecodedInstruction,
    ) -> Result<(), ExecutionError> {
        if state.pc != instruction.pc {
            return Err(ExecutionError::InvalidInstruction);
        }

        let operation = self.decode(instruction)?;

        let next_pc = instruction
            .next_pc()
            .ok_or(ExecutionError::AddressOverflow)?;

        match operation {
            Operation::Add {
                destination,
                source_a,
                source_b,
            } => {
                let a = state
                    .registers
                    .read(source_a)
                    .map_err(|_| ExecutionError::InvalidRegister)?;

                let b = state
                    .registers
                    .read(source_b)
                    .map_err(|_| ExecutionError::InvalidRegister)?;

                state
                    .registers
                    .write(destination, a.wrapping_add(b))
                    .map_err(|_| ExecutionError::InvalidRegister)?;

                state.pc = next_pc;
            }

            Operation::Sub {
                destination,
                source_a,
                source_b,
            }
            | Operation::Mul {
                destination,
                source_a,
                source_b,
            }
            | Operation::And {
                destination,
                source_a,
                source_b,
            }
            | Operation::Or {
                destination,
                source_a,
                source_b,
            }
            | Operation::Xor {
                destination,
                source_a,
                source_b,
            }
            | Operation::Equal {
                destination,
                source_a,
                source_b,
            }
            | Operation::LessThan {
                destination,
                source_a,
                source_b,
            }
            | Operation::GreaterThan {
                destination,
                source_a,
                source_b,
            } => {
                let a = state
                    .registers
                    .read(source_a)
                    .map_err(|_| ExecutionError::InvalidRegister)?;
                let b = state
                    .registers
                    .read(source_b)
                    .map_err(|_| ExecutionError::InvalidRegister)?;

                let result = match operation {
                    Operation::Sub { .. } => a.wrapping_sub(b),
                    Operation::Mul { .. } => a.wrapping_mul(b),
                    Operation::And { .. } => a & b,
                    Operation::Or { .. } => a | b,
                    Operation::Xor { .. } => a ^ b,
                    Operation::Equal { .. } => u32::from(a == b),
                    Operation::LessThan { .. } => u32::from((a as i32) < (b as i32)),
                    Operation::GreaterThan { .. } => u32::from((a as i32) > (b as i32)),
                    _ => unreachable!("matched binary operation"),
                };

                state
                    .registers
                    .write(destination, result)
                    .map_err(|_| ExecutionError::InvalidRegister)?;
                state.pc = next_pc;
            }

            Operation::Not {
                destination,
                source,
            } => {
                let value = state
                    .registers
                    .read(source)
                    .map_err(|_| ExecutionError::InvalidRegister)?;
                state
                    .registers
                    .write(destination, !value)
                    .map_err(|_| ExecutionError::InvalidRegister)?;
                state.pc = next_pc;
            }

            Operation::Nop => {
                state.pc = next_pc;
            }

            Operation::Call {
                window_increment,
                target,
            } => {
                let link_register = (window_increment as usize) * 4;

                // Return address:
                // bits 31..30 = window increment
                // bits 29..0  = lower 30 bits of the byte address
                let return_address = ((window_increment as u32) << 30) | (next_pc & 0x3FFF_FFFF);

                state
                    .registers
                    .write(link_register, return_address)
                    .map_err(|_| ExecutionError::InvalidRegister)?;

                state
                    .set_callinc(window_increment)
                    .map_err(|_| ExecutionError::InvalidInstruction)?;

                state.pc = target;
            }

            Operation::Entry {
                stack_register,
                frame_size,
            } => {
                let increment = state.callinc();

                if !(1..=3).contains(&increment) {
                    return Err(ExecutionError::InvalidInstruction);
                }

                // ENTRY reads the caller's stack pointer before
                // changing the register window.
                let old_stack_pointer = state
                    .registers
                    .read(stack_register)
                    .map_err(|_| ExecutionError::InvalidRegister)?;

                let new_stack_pointer = old_stack_pointer.wrapping_sub(frame_size);

                // Move to the callee's register window.
                state
                    .registers
                    .rotate_window(increment)
                    .map_err(|_| ExecutionError::InvalidInstruction)?;

                // Write the adjusted stack pointer into the new window.
                state
                    .registers
                    .write(stack_register, new_stack_pointer)
                    .map_err(|_| ExecutionError::InvalidRegister)?;

                state.pc = next_pc;
            }

            Operation::Retw => {
                // The return address is stored in the callee's a0.
                let link = state
                    .registers
                    .read(0)
                    .map_err(|_| ExecutionError::InvalidRegister)?;

                let increment = (link >> 30) as u8;

                if !(1..=3).contains(&increment) {
                    return Err(ExecutionError::InvalidInstruction);
                }

                // Restore the caller's address using the current PC's
                // upper two bits and the saved address's lower 30 bits.
                let return_pc = (instruction.pc & 0xC000_0000) | (link & 0x3FFF_FFFF);

                // Restore the caller's register window.
                let current_window = state.registers.window_base();
                let previous_window = (current_window + 16 - increment) % 16;

                state
                    .registers
                    .set_window_base(previous_window)
                    .map_err(|_| ExecutionError::InvalidInstruction)?;

                state
                    .set_callinc(increment)
                    .map_err(|_| ExecutionError::InvalidInstruction)?;

                state.pc = return_pc;
            }
            Operation::Jump { target } => {
                state.pc = target;
            }

            Operation::BranchZero { register, target } => {
                let value = state
                    .registers
                    .read(register)
                    .map_err(|_| ExecutionError::InvalidRegister)?;

                state.pc = if value == 0 { target } else { next_pc };
            }

            Operation::BranchNonZero { register, target } => {
                let value = state
                    .registers
                    .read(register)
                    .map_err(|_| ExecutionError::InvalidRegister)?;

                state.pc = if value != 0 { target } else { next_pc };
            }

            Operation::Unsupported => {
                return Err(ExecutionError::InvalidInstruction);
            }
        }

        state.advance_cycles(1);
        state.status = crate::state::CpuStatus::Running;

        Ok(())
    }
}

impl Default for Executor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::InstructionDecoder;

    const START_PC: u32 = 0x4000_0000;

    fn decode_raw(raw: u32, pc: u32) -> DecodedInstruction {
        let bytes = [raw as u8, (raw >> 8) as u8, (raw >> 16) as u8];

        InstructionDecoder::new().decode(pc, &bytes).unwrap()
    }

    #[test]
    fn test_add_instruction() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        state.registers.write(1, 10).unwrap();
        state.registers.write(2, 20).unwrap();

        let raw = 0x800000u32 | (3 << 12) | (2 << 8) | (1 << 4);
        let instruction = decode_raw(raw, START_PC);

        executor.execute(&mut state, &instruction).unwrap();

        assert_eq!(state.registers.read(3).unwrap(), 30);
        assert_eq!(state.pc, START_PC + 3);
        assert_eq!(state.cycles, 1);
    }

    #[test]
    fn test_add_overflow_wraps() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        state.registers.write(1, u32::MAX).unwrap();
        state.registers.write(2, 1).unwrap();

        let raw = 0x800000u32 | (3 << 12) | (2 << 8) | (1 << 4);
        let instruction = decode_raw(raw, START_PC);

        executor.execute(&mut state, &instruction).unwrap();

        assert_eq!(state.registers.read(3).unwrap(), 0);
    }

    #[test]
    fn test_nop_instruction() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        let instruction = decode_raw(0x0020F0, START_PC);

        executor.execute(&mut state, &instruction).unwrap();

        assert_eq!(state.pc, START_PC + 3);
        assert_eq!(state.cycles, 1);
    }

    #[test]
    fn test_unsupported_instruction() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        let instruction = decode_raw(0x000000, START_PC);

        assert_eq!(
            executor.execute(&mut state, &instruction),
            Err(ExecutionError::InvalidInstruction)
        );
    }

    #[test]
    fn test_wrong_program_counter() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        let instruction = decode_raw(0x0020F0, START_PC + 4);

        assert_eq!(
            executor.execute(&mut state, &instruction),
            Err(ExecutionError::InvalidInstruction)
        );
    }

    #[test]
    fn test_call4_instruction() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        // CALL4 with offset +1.
        let raw = (1u32 << 6) | (1u32 << 4) | 5;
        let instruction = decode_raw(raw, START_PC);

        executor.execute(&mut state, &instruction).unwrap();

        assert_eq!(state.callinc(), 1);
        assert_eq!(state.pc, START_PC + 8);

        // CALL4 stores the return address in caller a4.
        assert_eq!(state.registers.read(4).unwrap(), 0x4000_0003);
    }

    #[test]
    fn test_call8_instruction() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        let raw = (2u32 << 4) | 5;
        let instruction = decode_raw(raw, START_PC);

        executor.execute(&mut state, &instruction).unwrap();

        assert_eq!(state.callinc(), 2);
        assert_eq!(state.registers.read(8).unwrap() >> 30, 2);
    }

    #[test]
    fn test_call12_instruction() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        let raw = (3u32 << 4) | 5;
        let instruction = decode_raw(raw, START_PC);

        executor.execute(&mut state, &instruction).unwrap();

        assert_eq!(state.callinc(), 3);
        assert_eq!(state.registers.read(12).unwrap() >> 30, 3);
    }

    #[test]
    fn test_entry_rotates_window_and_allocates_stack() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        state.registers.write(1, 0x3FFB_0000).unwrap();
        state.set_callinc(1).unwrap();

        // ENTRY a1, 32
        // Frame size is encoded in units of 8 bytes.
        let raw = (4u32 << 12) | (1u32 << 8) | 0x36;
        let instruction = decode_raw(raw, START_PC);

        executor.execute(&mut state, &instruction).unwrap();

        assert_eq!(state.registers.window_base(), 1);
        assert_eq!(state.registers.read(1).unwrap(), 0x3FFA_FFE0);
        assert_eq!(state.pc, START_PC + 3);
    }

    #[test]
    fn test_retw_restores_window_and_returns() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        state.registers.rotate_window(1).unwrap();

        // Return address: increment 1, return PC 0x40000003.
        state.registers.write(0, 0x4000_0003).unwrap();

        state.pc = 0x4000_0100;

        let instruction = decode_raw(0x000090, state.pc);

        executor.execute(&mut state, &instruction).unwrap();

        assert_eq!(state.registers.window_base(), 0);
        assert_eq!(state.pc, 0x4000_0003);
    }

    #[test]
    fn test_entry_requires_callinc() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        let raw = (1u32 << 8) | 0x36;
        let instruction = decode_raw(raw, START_PC);

        assert_eq!(
            executor.execute(&mut state, &instruction),
            Err(ExecutionError::InvalidInstruction)
        );

        assert_eq!(state.registers.window_base(), 0);
    }
    #[test]
    fn test_call_entry_retw_sequence() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        // Начальный указатель стека.
        state.registers.write(1, 0x3FFB_0000).unwrap();

        // 1. CALL4: вызов функции.
        let call_raw = (1u32 << 6) | (1u32 << 4) | 5;
        let call_instruction = decode_raw(call_raw, START_PC);

        executor.execute(&mut state, &call_instruction).unwrap();

        assert_eq!(state.callinc(), 1);
        assert_eq!(state.pc, START_PC + 8);

        // 2. ENTRY: выделение стекового кадра и переключение окна.
        let entry_pc = state.pc;
        let entry_raw = (4u32 << 12) | (1u32 << 8) | 0x36;
        let entry_instruction = decode_raw(entry_raw, entry_pc);

        executor.execute(&mut state, &entry_instruction).unwrap();

        assert_eq!(state.registers.window_base(), 1);
        assert_eq!(state.registers.read(1).unwrap(), 0x3FFA_FFE0);

        // 3. RETW: возврат в вызывающую функцию.
        let retw_pc = state.pc;
        let retw_instruction = decode_raw(0x000090, retw_pc);

        executor.execute(&mut state, &retw_instruction).unwrap();

        assert_eq!(state.registers.window_base(), 0);
        assert_eq!(state.pc, START_PC + 3);
        assert_eq!(state.registers.read(1).unwrap(), 0x3FFB_0000);
        assert_eq!(state.cycles, 3);
    }

    #[test]
    fn test_jump_instruction() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        // JUMP: перейти на 12 байт вперёд после инструкции.
        let raw = 7u32 | (12u32 << 6);
        let instruction = decode_raw(raw, START_PC);

        executor.execute(&mut state, &instruction).unwrap();

        assert_eq!(state.pc, START_PC + 15);
        assert_eq!(state.cycles, 1);
    }

    #[test]
    fn test_branch_zero_taken() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        state.registers.write(1, 0).unwrap();

        // BEQZ a1: перейти, если значение равно нулю.
        let raw = 7u32 | (1u32 << 4) | (1u32 << 6) | (8u32 << 10);
        let instruction = decode_raw(raw, START_PC);

        executor.execute(&mut state, &instruction).unwrap();

        assert_eq!(state.pc, START_PC + 11);
    }

    #[test]
    fn test_branch_zero_not_taken() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        state.registers.write(1, 10).unwrap();

        let raw = 7u32 | (1u32 << 4) | (1u32 << 6) | (8u32 << 10);
        let instruction = decode_raw(raw, START_PC);

        executor.execute(&mut state, &instruction).unwrap();

        assert_eq!(state.pc, START_PC + 3);
    }

    #[test]
    fn test_branch_nonzero_taken() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        state.registers.write(1, 10).unwrap();

        // BNEZ a1: перейти, если значение не равно нулю.
        let raw = 7u32 | (2u32 << 4) | (1u32 << 6) | (8u32 << 10);
        let instruction = decode_raw(raw, START_PC);

        executor.execute(&mut state, &instruction).unwrap();

        assert_eq!(state.pc, START_PC + 11);
    }

    #[test]
    fn test_branch_nonzero_not_taken() {
        let executor = Executor::new();
        let mut state = CpuState::new();

        state.registers.write(1, 0).unwrap();

        let raw = 7u32 | (2u32 << 4) | (1u32 << 6) | (8u32 << 10);
        let instruction = decode_raw(raw, START_PC);

        executor.execute(&mut state, &instruction).unwrap();

        assert_eq!(state.pc, START_PC + 3);
    }

    fn binary_raw(op0: u32, destination: u32, source_a: u32, source_b: u32) -> u32 {
        op0 | (destination << 12) | (source_a << 8) | (source_b << 4)
    }

    fn extended_binary_raw(selector: u32, destination: u32, source_a: u32, source_b: u32) -> u32 {
        6 | (destination << 12) | (source_a << 8) | (source_b << 4) | (selector << 16)
    }

    #[test]
    fn test_sub_instruction() {
        let executor = Executor::new();
        let mut state = CpuState::new();
        state.registers.write(1, 25).unwrap();
        state.registers.write(2, 9).unwrap();
        let instruction = decode_raw(binary_raw(1, 3, 1, 2), START_PC);
        executor.execute(&mut state, &instruction).unwrap();
        assert_eq!(state.registers.read(3).unwrap(), 16);
        assert_eq!(state.pc, START_PC + 3);
    }

    #[test]
    fn test_mul_instruction_wraps() {
        let executor = Executor::new();
        let mut state = CpuState::new();
        state.registers.write(1, u32::MAX).unwrap();
        state.registers.write(2, 2).unwrap();
        let instruction = decode_raw(binary_raw(2, 3, 1, 2), START_PC);
        executor.execute(&mut state, &instruction).unwrap();
        assert_eq!(state.registers.read(3).unwrap(), u32::MAX - 1);
    }

    #[test]
    fn test_bitwise_instructions() {
        let executor = Executor::new();
        let mut state = CpuState::new();
        state.registers.write(1, 0b1100).unwrap();
        state.registers.write(2, 0b1010).unwrap();

        for (op0, expected) in [(3, 0b1000), (4, 0b1110), (6, 0b0110)] {
            let pc = state.pc;
            let instruction = decode_raw(binary_raw(op0, 3, 1, 2), pc);
            executor.execute(&mut state, &instruction).unwrap();
            assert_eq!(state.registers.read(3).unwrap(), expected);
        }
    }

    #[test]
    fn test_not_instruction() {
        let executor = Executor::new();
        let mut state = CpuState::new();
        state.registers.write(1, 0x00FF_00FF).unwrap();
        let instruction = decode_raw(extended_binary_raw(4, 3, 1, 0), START_PC);
        executor.execute(&mut state, &instruction).unwrap();
        assert_eq!(state.registers.read(3).unwrap(), 0xFF00_FF00);
    }

    #[test]
    fn test_comparison_instructions() {
        let executor = Executor::new();
        let mut state = CpuState::new();
        state.registers.write(1, 10).unwrap();
        state.registers.write(2, 20).unwrap();

        let eq = decode_raw(extended_binary_raw(1, 3, 1, 2), state.pc);
        executor.execute(&mut state, &eq).unwrap();
        assert_eq!(state.registers.read(3).unwrap(), 0);

        let lt = decode_raw(extended_binary_raw(2, 4, 1, 2), state.pc);
        executor.execute(&mut state, &lt).unwrap();
        assert_eq!(state.registers.read(4).unwrap(), 1);

        let gt = decode_raw(extended_binary_raw(3, 5, 2, 1), state.pc);
        executor.execute(&mut state, &gt).unwrap();
        assert_eq!(state.registers.read(5).unwrap(), 1);
    }

    #[test]
    fn test_comparisons_are_signed() {
        let executor = Executor::new();
        let mut state = CpuState::new();
        state.registers.write(1, u32::MAX).unwrap(); // -1 as i32
        state.registers.write(2, 1).unwrap();
        let instruction = decode_raw(extended_binary_raw(2, 3, 1, 2), START_PC);
        executor.execute(&mut state, &instruction).unwrap();
        assert_eq!(state.registers.read(3).unwrap(), 1);
    }
}
