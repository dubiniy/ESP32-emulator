use crate::state::CpuStatus;
use crate::{
    Cpu, CpuArchitecture, CpuError, CpuSnapshot, CpuState, CpuStatus as PublicCpuStatus,
    ExceptionCause, Executor, InstructionDecoder, StepResult,
};
use rusty32_memory::MemoryAccess;

pub struct XtensaCpu {
    state: CpuState,
    decoder: InstructionDecoder,
    executor: Executor,
}

impl XtensaCpu {
    pub fn new() -> Self {
        let mut state = CpuState::new();
        state.status = CpuStatus::Running;

        Self {
            state,
            decoder: InstructionDecoder::new(),
            executor: Executor::new(),
        }
    }

    pub fn state(&self) -> &CpuState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut CpuState {
        &mut self.state
    }

    /// Запрашивает прерывание уровня 1..=15.
    pub fn raise_interrupt(&mut self, level: u8) -> Result<(), &'static str> {
        self.state.raise_interrupt(level)
    }

    /// Разрешает или запрещает конкретный уровень прерывания.
    pub fn enable_interrupt(&mut self, level: u8) -> Result<(), &'static str> {
        self.state.set_interrupt_enabled(level, true)
    }

    pub fn disable_interrupt(&mut self, level: u8) -> Result<(), &'static str> {
        self.state.set_interrupt_enabled(level, false)
    }

    /// Настраивает базовый адрес таблицы обработчиков прерываний.
    pub fn set_interrupt_vector_base(&mut self, address: u32) {
        self.state.interrupt_vector_base = address;
    }

    /// Возвращает CPU из обработчика исключения или прерывания.
    pub fn return_from_exception(&mut self) -> bool {
        self.state.return_from_exception()
    }

    /// Программно переводит CPU в обработчик исключения.
    pub fn raise_exception(&mut self, cause: ExceptionCause) {
        self.state.enter_exception(cause);
    }

    // Rusty32 demonstration LOAD/STORE family.
    //
    // op0 = 6
    // op1 = 5: byte, 6: halfword, 7: word
    // op2 = 0: LOAD, 1: STORE
    //
    // destination/source register: bits 15..12
    // base address register: bits 11..8
    // signed offset: bits 7..4
    //
    // Offset range: -8..=7 bytes.
    fn execute_memory_instruction(
        &mut self,
        instruction: &crate::DecodedInstruction,
        memory: &mut dyn MemoryAccess,
    ) -> Result<bool, CpuError> {
        if instruction.width != crate::InstructionWidth::Bits24 {
            return Ok(false);
        }

        let raw = instruction.raw & 0x00FF_FFFF;
        let op0 = raw & 0x0F;
        let op1 = (raw >> 16) & 0x0F;
        let op2 = (raw >> 20) & 0x0F;

        if op0 != 6 || !(5..=7).contains(&op1) || op2 > 1 {
            return Ok(false);
        }

        if self.state.pc != instruction.pc {
            return Err(CpuError::IllegalInstruction {
                pc: instruction.pc,
                instruction: instruction.raw,
            });
        }

        let data_register = ((raw >> 12) & 0x0F) as usize;
        let base_register = ((raw >> 8) & 0x0F) as usize;

        let encoded_offset = ((raw >> 4) & 0x0F) as i32;
        let offset = if encoded_offset & 0x08 != 0 {
            encoded_offset - 16
        } else {
            encoded_offset
        };

        let base =
            self.state
                .registers
                .read(base_register)
                .map_err(|_| CpuError::IllegalInstruction {
                    pc: instruction.pc,
                    instruction: instruction.raw,
                })?;

        let address = base as i64 + offset as i64;

        if !(0..=u32::MAX as i64).contains(&address) {
            return Err(CpuError::IllegalInstruction {
                pc: instruction.pc,
                instruction: instruction.raw,
            });
        }

        let address = address as u32;

        let result = if op2 == 0 {
            // LOAD
            let value = match op1 {
                5 => memory.read_u8(address).map(u32::from),
                6 => {
                    let low = memory.read_u8(address);
                    let high_address = address.checked_add(1);

                    match (low, high_address) {
                        (Ok(low), Some(high_address)) => memory
                            .read_u8(high_address)
                            .map(|high| u16::from_le_bytes([low, high]) as u32),
                        (Err(error), _) => Err(error),
                        (_, None) => {
                            return Err(CpuError::Memory("Memory address overflow".to_string()));
                        }
                    }
                }
                7 => memory.read_u32(address),
                _ => unreachable!(),
            }
            .map_err(|error| CpuError::Memory(error.to_string()))?;

            self.state
                .registers
                .write(data_register, value)
                .map_err(|_| CpuError::IllegalInstruction {
                    pc: instruction.pc,
                    instruction: instruction.raw,
                })?;

            Ok(())
        } else {
            // STORE
            let value = self.state.registers.read(data_register).map_err(|_| {
                CpuError::IllegalInstruction {
                    pc: instruction.pc,
                    instruction: instruction.raw,
                }
            })?;

            match op1 {
                5 => memory.write_u8(address, value as u8),
                6 => {
                    let bytes = (value as u16).to_le_bytes();
                    memory.write_u8(address, bytes[0]).and_then(|_| {
                        let high_address = address
                            .checked_add(1)
                            .ok_or(rusty32_memory::MemoryError::AddressOverflow)?;
                        memory.write_u8(high_address, bytes[1])
                    })
                }
                7 => memory.write_u32(address, value),
                _ => unreachable!(),
            }
            .map_err(|error| CpuError::Memory(error.to_string()))?;

            Ok(())
        };

        result?;

        let next_pc = instruction
            .next_pc()
            .ok_or_else(|| CpuError::Memory("Instruction address overflow".to_string()))?;

        self.state.pc = next_pc;
        self.state.advance_cycles(1);
        self.state.status = CpuStatus::Running;

        Ok(true)
    }

    fn exception_step(&mut self, pc_before: u32, cause: ExceptionCause) -> StepResult {
        self.state.enter_exception(cause);
        self.state.advance_cycles(1);

        StepResult {
            pc_before,
            pc_after: self.state.pc,
            cycles: 1,
            status: PublicCpuStatus::Running,
        }
    }
}

impl Default for XtensaCpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu for XtensaCpu {
    fn architecture(&self) -> CpuArchitecture {
        CpuArchitecture::XtensaLX6
    }

    fn reset(&mut self) {
        self.state.reset();
        self.state.status = CpuStatus::Running;
    }

    fn step(&mut self, memory: &mut dyn MemoryAccess) -> Result<StepResult, CpuError> {
        if self.state.status != CpuStatus::Running {
            return Err(CpuError::InvalidState("CPU is not running".to_string()));
        }

        let pc_before = self.state.pc;
        let cycles_before = self.state.cycles;

        // Сначала проверяем ожидающие прерывания.
        if self.state.take_pending_interrupt().is_some() {
            self.state.advance_cycles(1);

            return Ok(StepResult {
                pc_before,
                pc_after: self.state.pc,
                cycles: 1,
                status: PublicCpuStatus::Running,
            });
        }

        // Получаем инструкцию.
        let instruction = match self.decoder.fetch(pc_before, memory) {
            Ok(instruction) => instruction,

            Err(crate::DecodeError::Memory(_)) => {
                return Ok(self.exception_step(pc_before, ExceptionCause::MemoryAccess));
            }

            Err(_) => {
                return Ok(self.exception_step(pc_before, ExceptionCause::IllegalInstruction));
            }
        };

        // Проверяем LOAD/STORE.
        let memory_instruction = match self.execute_memory_instruction(&instruction, memory) {
            Ok(result) => result,

            Err(CpuError::Memory(_)) => {
                return Ok(self.exception_step(pc_before, ExceptionCause::MemoryAccess));
            }

            Err(CpuError::IllegalInstruction { .. }) => {
                return Ok(self.exception_step(pc_before, ExceptionCause::IllegalInstruction));
            }

            Err(error) => return Err(error),
        };

        // Если это не LOAD/STORE, передаём инструкцию executor.
        if !memory_instruction {
            if self
                .executor
                .execute(&mut self.state, &instruction)
                .is_err()
            {
                return Ok(self.exception_step(pc_before, ExceptionCause::IllegalInstruction));
            }
        }

        let cycles = (self.state.cycles - cycles_before) as u32;

        Ok(StepResult {
            pc_before,
            pc_after: self.state.pc,
            cycles,
            status: PublicCpuStatus::Running,
        })
    }

    fn snapshot(&self) -> CpuSnapshot {
        CpuSnapshot {
            architecture: CpuArchitecture::XtensaLX6,
            pc: self.state.pc,
            cycles: self.state.cycles,
            status: match self.state.status {
                CpuStatus::Running => PublicCpuStatus::Running,
                CpuStatus::Halted => PublicCpuStatus::Halted,
                CpuStatus::WaitingForInterrupt => PublicCpuStatus::WaitingForInterrupt,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty32_memory::{MemoryBus, MemoryRegion, MemoryType};

    const CODE_START: u32 = 0x4000_0000;
    const DATA_START: u32 = 0x3FFB_0000;

    fn create_memory() -> MemoryBus {
        let mut memory = MemoryBus::new();

        memory
            .map_region(MemoryRegion::new(
                "Instruction RAM",
                CODE_START,
                4096,
                MemoryType::Ram,
            ))
            .unwrap();

        memory
            .map_region(MemoryRegion::new(
                "Data RAM",
                DATA_START,
                4096,
                MemoryType::Ram,
            ))
            .unwrap();

        memory
    }

    fn memory_instruction(
        operation: u32,
        data_register: u32,
        base_register: u32,
        offset: i32,
    ) -> [u8; 3] {
        let encoded_offset = (offset as u32) & 0x0F;
        let op2 = if operation >= 8 { 1 } else { 0 };
        let selector = if operation >= 8 {
            operation - 8
        } else {
            operation
        };

        let raw = 6
            | (data_register << 12)
            | (base_register << 8)
            | (encoded_offset << 4)
            | (selector << 16)
            | (op2 << 20);

        [raw as u8, (raw >> 8) as u8, (raw >> 16) as u8]
    }

    #[test]
    fn test_step_executes_nop_from_memory() {
        let mut memory = create_memory();
        memory.write_bytes(CODE_START, &[0xF0, 0x20, 0x00]).unwrap();

        let mut cpu = XtensaCpu::new();
        let result = cpu.step(&mut memory).unwrap();

        assert_eq!(result.pc_before, CODE_START);
        assert_eq!(result.pc_after, CODE_START + 3);
        assert_eq!(result.cycles, 1);
        assert_eq!(result.status, PublicCpuStatus::Running);
        assert_eq!(cpu.state().pc, CODE_START + 3);
        assert_eq!(cpu.state().cycles, 1);
    }

    #[test]
    fn test_instruction_sequence() {
        let mut memory = create_memory();

        let add_1 = 0x800000u32 | (3 << 12) | (2 << 8) | (1 << 4);
        let add_2 = 0x800000u32 | (4 << 12) | (3 << 8) | (1 << 4);

        let instructions = [
            add_1 as u8,
            (add_1 >> 8) as u8,
            (add_1 >> 16) as u8,
            add_2 as u8,
            (add_2 >> 8) as u8,
            (add_2 >> 16) as u8,
            0xF0,
            0x20,
            0x00,
        ];

        memory.write_bytes(CODE_START, &instructions).unwrap();

        let mut cpu = XtensaCpu::new();
        cpu.state_mut().registers.write(1, 10).unwrap();
        cpu.state_mut().registers.write(2, 20).unwrap();

        let first = cpu.step(&mut memory).unwrap();
        let second = cpu.step(&mut memory).unwrap();
        let third = cpu.step(&mut memory).unwrap();

        assert_eq!(first.pc_after, CODE_START + 3);
        assert_eq!(second.pc_after, CODE_START + 6);
        assert_eq!(third.pc_after, CODE_START + 9);
        assert_eq!(cpu.state().registers.read(3).unwrap(), 30);
        assert_eq!(cpu.state().registers.read(4).unwrap(), 40);
        assert_eq!(cpu.state().cycles, 3);
    }

    #[test]
    fn test_load8_from_memory() {
        let mut memory = create_memory();
        memory.write_u8(DATA_START + 4, 0xAB).unwrap();

        let instruction = memory_instruction(5, 2, 1, 4);
        memory.write_bytes(CODE_START, &instruction).unwrap();

        let mut cpu = XtensaCpu::new();
        cpu.state_mut().registers.write(1, DATA_START).unwrap();

        cpu.step(&mut memory).unwrap();

        assert_eq!(cpu.state().registers.read(2).unwrap(), 0xAB);
        assert_eq!(cpu.state().pc, CODE_START + 3);
        assert_eq!(cpu.state().cycles, 1);
    }

    #[test]
    fn test_load16_little_endian() {
        let mut memory = create_memory();
        memory.write_u8(DATA_START, 0x34).unwrap();
        memory.write_u8(DATA_START + 1, 0x12).unwrap();

        let instruction = memory_instruction(6, 2, 1, 0);
        memory.write_bytes(CODE_START, &instruction).unwrap();

        let mut cpu = XtensaCpu::new();
        cpu.state_mut().registers.write(1, DATA_START).unwrap();

        cpu.step(&mut memory).unwrap();

        assert_eq!(cpu.state().registers.read(2).unwrap(), 0x1234);
    }

    #[test]
    fn test_load32_from_memory() {
        let mut memory = create_memory();
        memory.write_u32(DATA_START, 0x1234_5678).unwrap();

        let instruction = memory_instruction(7, 2, 1, 0);
        memory.write_bytes(CODE_START, &instruction).unwrap();

        let mut cpu = XtensaCpu::new();
        cpu.state_mut().registers.write(1, DATA_START).unwrap();

        cpu.step(&mut memory).unwrap();

        assert_eq!(cpu.state().registers.read(2).unwrap(), 0x1234_5678);
    }

    #[test]
    fn test_store8_to_memory() {
        let mut memory = create_memory();

        let instruction = memory_instruction(13, 2, 1, 3);
        memory.write_bytes(CODE_START, &instruction).unwrap();

        let mut cpu = XtensaCpu::new();
        cpu.state_mut().registers.write(1, DATA_START).unwrap();
        cpu.state_mut().registers.write(2, 0xABCD).unwrap();

        cpu.step(&mut memory).unwrap();

        assert_eq!(memory.read_u8(DATA_START + 3).unwrap(), 0xCD);
    }

    #[test]
    fn test_store16_little_endian() {
        let mut memory = create_memory();

        let instruction = memory_instruction(14, 2, 1, 0);
        memory.write_bytes(CODE_START, &instruction).unwrap();

        let mut cpu = XtensaCpu::new();
        cpu.state_mut().registers.write(1, DATA_START).unwrap();
        cpu.state_mut().registers.write(2, 0x1234).unwrap();

        cpu.step(&mut memory).unwrap();

        assert_eq!(memory.read_u8(DATA_START).unwrap(), 0x34);
        assert_eq!(memory.read_u8(DATA_START + 1).unwrap(), 0x12);
    }

    #[test]
    fn test_store32_to_memory() {
        let mut memory = create_memory();

        let instruction = memory_instruction(15, 2, 1, 0);
        memory.write_bytes(CODE_START, &instruction).unwrap();

        let mut cpu = XtensaCpu::new();
        cpu.state_mut().registers.write(1, DATA_START).unwrap();
        cpu.state_mut().registers.write(2, 0x1234_5678).unwrap();

        cpu.step(&mut memory).unwrap();

        assert_eq!(memory.read_u32(DATA_START).unwrap(), 0x1234_5678);
    }

    #[test]
    fn test_load_with_negative_offset() {
        let mut memory = create_memory();
        memory.write_u8(DATA_START + 4, 0x5A).unwrap();

        let instruction = memory_instruction(5, 2, 1, -4);
        memory.write_bytes(CODE_START, &instruction).unwrap();

        let mut cpu = XtensaCpu::new();
        cpu.state_mut().registers.write(1, DATA_START + 8).unwrap();

        cpu.step(&mut memory).unwrap();

        assert_eq!(cpu.state().registers.read(2).unwrap(), 0x5A);
    }

    #[test]
    fn test_step_with_unmapped_memory() {
        let mut memory = MemoryBus::new();
        let mut cpu = XtensaCpu::new();

        let result = cpu.step(&mut memory).unwrap();

        assert_eq!(result.pc_before, CODE_START);
        assert_eq!(result.pc_after, 0x400000A0);
        assert_eq!(result.cycles, 1);

        assert_eq!(cpu.state().pc, 0x400000A0);
        assert_eq!(cpu.state().cycles, 1);
        assert_eq!(
            cpu.state().exception_cause,
            Some(ExceptionCause::MemoryAccess)
        );
        assert_eq!(cpu.state().exception_pc, CODE_START);
    }

    #[test]
    fn test_step_when_cpu_is_halted() {
        let mut memory = MemoryBus::new();
        let mut cpu = XtensaCpu::new();

        cpu.state_mut().status = CpuStatus::Halted;

        let result = cpu.step(&mut memory);

        assert!(matches!(result, Err(CpuError::InvalidState(_))));
        assert_eq!(cpu.state().pc, CODE_START);
        assert_eq!(cpu.state().cycles, 0);
    }

    #[test]
    fn test_interrupt_is_serviced_before_instruction() {
        let mut memory = create_memory();

        memory.write_bytes(CODE_START, &[0xF0, 0x20, 0x00]).unwrap();

        let mut cpu = XtensaCpu::new();

        cpu.set_interrupt_vector_base(0x40000200);
        cpu.raise_interrupt(3).unwrap();
        cpu.enable_interrupt(3).unwrap();

        let result = cpu.step(&mut memory).unwrap();

        assert_eq!(result.pc_before, CODE_START);
        assert_eq!(result.pc_after, 0x40000200 + 3 * 0x20);
        assert_eq!(result.cycles, 1);
        assert_eq!(cpu.state().exception_pc, CODE_START);
        assert_eq!(
            cpu.state().exception_cause,
            Some(ExceptionCause::Interrupt(3))
        );
    }

    #[test]
    fn test_disabled_interrupt_does_not_interrupt_execution() {
        let mut memory = create_memory();

        memory.write_bytes(CODE_START, &[0xF0, 0x20, 0x00]).unwrap();

        let mut cpu = XtensaCpu::new();

        cpu.raise_interrupt(3).unwrap();

        let result = cpu.step(&mut memory).unwrap();

        assert_eq!(result.pc_after, CODE_START + 3);
        assert_ne!(cpu.state().pending_interrupts & (1 << 3), 0);
    }

    #[test]
    fn test_return_from_interrupt_restores_pc() {
        let mut memory = create_memory();

        memory.write_bytes(CODE_START, &[0xF0, 0x20, 0x00]).unwrap();

        let mut cpu = XtensaCpu::new();

        cpu.raise_interrupt(2).unwrap();
        cpu.enable_interrupt(2).unwrap();

        cpu.step(&mut memory).unwrap();

        assert_eq!(cpu.state().pc, 0x40000100 + 2 * 0x20);

        assert!(cpu.return_from_exception());

        assert_eq!(cpu.state().pc, CODE_START);
        assert_eq!(cpu.state().exception_cause, None);
    }

    #[test]
    fn test_load_memory_error_enters_exception_handler() {
        let mut memory = create_memory();

        let instruction = memory_instruction(5, 2, 1, 0);
        memory.write_bytes(CODE_START, &instruction).unwrap();

        let mut cpu = XtensaCpu::new();
        cpu.state_mut().registers.write(1, 0x50000000).unwrap();

        let result = cpu.step(&mut memory).unwrap();

        assert_eq!(result.pc_after, 0x400000A0);
        assert_eq!(
            cpu.state().exception_cause,
            Some(ExceptionCause::MemoryAccess)
        );
        assert_eq!(cpu.state().exception_pc, CODE_START);
    }
}
