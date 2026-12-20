use crate::registers::RegisterFile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuStatus {
    Running,
    Halted,
    WaitingForInterrupt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExceptionCause {
    IllegalInstruction,
    MemoryAccess,
    Interrupt(u8),
}

#[derive(Debug, Clone)]
pub struct CpuState {
    pub registers: RegisterFile,
    pub pc: u32,
    pub ps: u32,
    pub sar: u8,
    pub cycles: u64,
    pub status: CpuStatus,

    pub pending_interrupts: u32,
    pub interrupt_enable_mask: u32,
    pub interrupt_vector_base: u32,

    pub exception_pc: u32,
    pub exception_cause: Option<ExceptionCause>,
    pub exception_vector_base: u32,
}

impl CpuState {
    const CALLINC_SHIFT: u32 = 16;
    const CALLINC_MASK: u32 = 0b11 << Self::CALLINC_SHIFT;

    pub fn new() -> Self {
        Self {
            registers: RegisterFile::new(),
            pc: 0x40000000,
            ps: 0,
            sar: 0,
            cycles: 0,
            status: CpuStatus::Halted,

            pending_interrupts: 0,
            interrupt_enable_mask: 0,
            interrupt_vector_base: 0x40000100,

            exception_pc: 0,
            exception_cause: None,
            exception_vector_base: 0x40000080,
        }
    }

    pub fn reset(&mut self) {
        self.registers.reset();
        self.pc = 0x40000000;
        self.ps = 0;
        self.sar = 0;
        self.cycles = 0;
        self.status = CpuStatus::Halted;

        self.pending_interrupts = 0;
        self.interrupt_enable_mask = 0;
        self.interrupt_vector_base = 0x40000100;

        self.exception_pc = 0;
        self.exception_cause = None;
        self.exception_vector_base = 0x40000080;
    }

    pub fn advance_cycles(&mut self, amount: u64) {
        self.cycles = self.cycles.saturating_add(amount);
    }

    pub fn callinc(&self) -> u8 {
        ((self.ps & Self::CALLINC_MASK) >> Self::CALLINC_SHIFT) as u8
    }

    pub fn set_callinc(&mut self, value: u8) -> Result<(), &'static str> {
        if value > 3 {
            return Err("CALLINC must be between 0 and 3");
        }

        self.ps &= !Self::CALLINC_MASK;
        self.ps |= (value as u32) << Self::CALLINC_SHIFT;
        Ok(())
    }

    /// Добавляет запрос прерывания уровня 1..=15.
    pub fn raise_interrupt(&mut self, level: u8) -> Result<(), &'static str> {
        if !(1..=15).contains(&level) {
            return Err("Interrupt level must be between 1 and 15");
        }

        self.pending_interrupts |= 1u32 << level;
        Ok(())
    }

    pub fn clear_interrupt(&mut self, level: u8) -> Result<(), &'static str> {
        if !(1..=15).contains(&level) {
            return Err("Interrupt level must be between 1 and 15");
        }

        self.pending_interrupts &= !(1u32 << level);
        Ok(())
    }

    pub fn set_interrupt_enabled(&mut self, level: u8, enabled: bool) -> Result<(), &'static str> {
        if !(1..=15).contains(&level) {
            return Err("Interrupt level must be between 1 and 15");
        }

        let bit = 1u32 << level;

        if enabled {
            self.interrupt_enable_mask |= bit;
        } else {
            self.interrupt_enable_mask &= !bit;
        }

        Ok(())
    }

    /// Выбирает самое приоритетное разрешённое прерывание.
    /// При выборе сохраняет PC и переводит CPU на адрес обработчика.
    pub fn take_pending_interrupt(&mut self) -> Option<u8> {
        let active = self.pending_interrupts & self.interrupt_enable_mask;

        if active == 0 {
            return None;
        }

        let level = (31 - active.leading_zeros()) as u8;

        self.pending_interrupts &= !(1u32 << level);
        self.exception_pc = self.pc;
        self.exception_cause = Some(ExceptionCause::Interrupt(level));
        self.pc = self
            .interrupt_vector_base
            .wrapping_add((level as u32) * 0x20);

        Some(level)
    }

    /// Запоминает программное исключение и переводит CPU
    /// на соответствующий адрес обработчика.
    pub fn enter_exception(&mut self, cause: ExceptionCause) {
        self.exception_pc = self.pc;
        self.exception_cause = Some(cause);

        let offset = match cause {
            ExceptionCause::IllegalInstruction => 0x00,
            ExceptionCause::MemoryAccess => 0x20,
            ExceptionCause::Interrupt(level) => (level as u32) * 0x20,
        };

        self.pc = self.exception_vector_base.wrapping_add(offset);
    }

    /// Возвращает CPU к сохранённому адресу.
    pub fn return_from_exception(&mut self) -> bool {
        if self.exception_cause.is_none() {
            return false;
        }

        self.pc = self.exception_pc;
        self.exception_cause = None;
        true
    }
}

impl Default for CpuState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_state_is_halted() {
        let state = CpuState::new();
        assert_eq!(state.status, CpuStatus::Halted);
        assert_eq!(state.pc, 0x40000000);
    }

    #[test]
    fn cycles_are_advanced() {
        let mut state = CpuState::new();
        state.advance_cycles(5);
        assert_eq!(state.cycles, 5);
    }

    #[test]
    fn reset_restores_initial_state() {
        let mut state = CpuState::new();
        state.pc = 0x12345678;
        state.cycles = 100;
        state.raise_interrupt(3).unwrap();

        state.reset();

        assert_eq!(state.pc, 0x40000000);
        assert_eq!(state.cycles, 0);
        assert_eq!(state.pending_interrupts, 0);
    }

    #[test]
    fn callinc_values_are_supported() {
        let mut state = CpuState::new();

        for value in 0..=3 {
            state.set_callinc(value).unwrap();
            assert_eq!(state.callinc(), value);
        }
    }

    #[test]
    fn invalid_callinc_is_rejected() {
        let mut state = CpuState::new();
        assert!(state.set_callinc(4).is_err());
    }

    #[test]
    fn callinc_preserves_other_ps_bits() {
        let mut state = CpuState::new();
        state.ps = 0xA5A5000F;

        let original_other_bits = state.ps & !(0b11 << 16);

        state.set_callinc(2).unwrap();

        assert_eq!(state.ps & !(0b11 << 16), original_other_bits);
        assert_eq!(state.callinc(), 2);
    }

    #[test]
    fn interrupt_is_queued_and_serviced_by_priority() {
        let mut state = CpuState::new();
        state.pc = 0x40001000;

        state.raise_interrupt(2).unwrap();
        state.raise_interrupt(5).unwrap();
        state.set_interrupt_enabled(2, true).unwrap();
        state.set_interrupt_enabled(5, true).unwrap();

        assert_eq!(state.take_pending_interrupt(), Some(5));
        assert_eq!(state.exception_pc, 0x40001000);
        assert_eq!(state.exception_cause, Some(ExceptionCause::Interrupt(5)));
        assert_eq!(state.pc, 0x40000100 + 5 * 0x20);
        assert_ne!(state.pending_interrupts & (1 << 2), 0);
    }

    #[test]
    fn disabled_interrupt_is_not_serviced() {
        let mut state = CpuState::new();
        state.raise_interrupt(3).unwrap();

        assert_eq!(state.take_pending_interrupt(), None);
        assert_ne!(state.pending_interrupts & (1 << 3), 0);
    }

    #[test]
    fn exception_return_restores_pc() {
        let mut state = CpuState::new();
        state.pc = 0x40001234;

        state.enter_exception(ExceptionCause::IllegalInstruction);

        assert_eq!(state.pc, state.exception_vector_base);
        assert!(state.return_from_exception());
        assert_eq!(state.pc, 0x40001234);
        assert_eq!(state.exception_cause, None);
    }
}
