use rusty32_cpu::{ArchitecturalCpuStatus, Cpu, CpuError, ExceptionCause, XtensaCpu};
use rusty32_memory::MemoryAccess;
use std::collections::BTreeSet;
use std::fmt;

#[derive(Debug)]
pub enum DebuggerError {
    Cpu(CpuError),
    InvalidRegister(usize),
}

impl fmt::Display for DebuggerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cpu(error) => write!(f, "Debugger CPU error: {error}"),
            Self::InvalidRegister(index) => {
                write!(f, "Invalid register index: {index}")
            }
        }
    }
}

impl std::error::Error for DebuggerError {}

impl From<CpuError> for DebuggerError {
    fn from(error: CpuError) -> Self {
        Self::Cpu(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugSnapshot {
    pub pc: u32,
    pub cycles: u64,
    pub status: ArchitecturalCpuStatus,
    pub registers: [u32; 16],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebugStep {
    pub pc_before: u32,
    pub pc_after: u32,
    pub cycles: u32,
}

#[derive(Debug, Default)]
pub struct Debugger {
    breakpoints: BTreeSet<u32>,
    skip_once: Option<u32>,
}

impl Debugger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_breakpoint(&mut self, address: u32) -> bool {
        self.breakpoints.insert(address)
    }

    pub fn remove_breakpoint(&mut self, address: u32) -> bool {
        self.breakpoints.remove(&address)
    }

    pub fn clear_breakpoints(&mut self) {
        self.breakpoints.clear();
        self.skip_once = None;
    }

    /// Пропускает текущую точку останова ровно один раз при продолжении.
    pub fn resume(&mut self, address: u32) {
        if self.breakpoints.contains(&address) {
            self.skip_once = Some(address);
        }
    }

    pub fn has_breakpoint(&self, address: u32) -> bool {
        self.breakpoints.contains(&address)
    }

    pub fn breakpoints(&self) -> Vec<u32> {
        self.breakpoints.iter().copied().collect()
    }

    pub fn snapshot(&self, cpu: &XtensaCpu) -> DebugSnapshot {
        let state = cpu.state();

        let registers = std::array::from_fn(|index| state.registers.read(index).unwrap_or(0));

        DebugSnapshot {
            pc: state.pc,
            cycles: state.cycles,
            status: state.status,
            registers,
        }
    }

    pub fn read_register(&self, cpu: &XtensaCpu, index: usize) -> Result<u32, DebuggerError> {
        cpu.state()
            .registers
            .read(index)
            .map_err(|_| DebuggerError::InvalidRegister(index))
    }

    pub fn write_register(
        &self,
        cpu: &mut XtensaCpu,
        index: usize,
        value: u32,
    ) -> Result<(), DebuggerError> {
        cpu.state_mut()
            .registers
            .write(index, value)
            .map_err(|_| DebuggerError::InvalidRegister(index))
    }

    pub fn step(
        &self,
        cpu: &mut XtensaCpu,
        memory: &mut dyn MemoryAccess,
    ) -> Result<DebugStep, DebuggerError> {
        let result = cpu.step(memory)?;

        Ok(DebugStep {
            pc_before: result.pc_before,
            pc_after: result.pc_after,
            cycles: result.cycles,
        })
    }

    pub fn should_break(&mut self, cpu: &XtensaCpu) -> bool {
        let pc = cpu.state().pc;

        if self.skip_once == Some(pc) {
            self.skip_once = None;
            return false;
        }

        self.has_breakpoint(pc)
    }

    pub fn raise_exception(&self, cpu: &mut XtensaCpu, cause: ExceptionCause) {
        cpu.raise_exception(cause);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty32_memory::{MemoryBus, MemoryRegion, MemoryType};

    const ROM_BASE: u32 = 0x4000_0000;

    fn create_memory() -> MemoryBus {
        let mut memory = MemoryBus::new();

        memory
            .map_region(MemoryRegion::new(
                "Test ROM",
                ROM_BASE,
                4096,
                MemoryType::Ram,
            ))
            .unwrap();

        memory
    }

    #[test]
    fn breakpoint_can_be_added_and_removed() {
        let mut debugger = Debugger::new();

        assert!(debugger.add_breakpoint(ROM_BASE));
        assert!(debugger.has_breakpoint(ROM_BASE));

        assert!(debugger.remove_breakpoint(ROM_BASE));
        assert!(!debugger.has_breakpoint(ROM_BASE));
    }

    #[test]
    fn duplicate_breakpoint_is_not_added_twice() {
        let mut debugger = Debugger::new();

        assert!(debugger.add_breakpoint(ROM_BASE));
        assert!(!debugger.add_breakpoint(ROM_BASE));

        assert_eq!(debugger.breakpoints(), vec![ROM_BASE]);
    }

    #[test]
    fn breakpoints_are_returned_in_address_order() {
        let mut debugger = Debugger::new();

        debugger.add_breakpoint(ROM_BASE + 6);
        debugger.add_breakpoint(ROM_BASE);
        debugger.add_breakpoint(ROM_BASE + 3);

        assert_eq!(
            debugger.breakpoints(),
            vec![ROM_BASE, ROM_BASE + 3, ROM_BASE + 6]
        );
    }

    #[test]
    fn snapshot_contains_cpu_state_and_registers() {
        let debugger = Debugger::new();
        let mut cpu = XtensaCpu::new();

        cpu.state_mut().registers.write(1, 123).unwrap();

        let snapshot = debugger.snapshot(&cpu);

        assert_eq!(snapshot.pc, ROM_BASE);
        assert_eq!(snapshot.registers[1], 123);
    }

    #[test]
    fn register_read_and_write_work() {
        let debugger = Debugger::new();
        let mut cpu = XtensaCpu::new();

        debugger.write_register(&mut cpu, 2, 456).unwrap();

        assert_eq!(debugger.read_register(&cpu, 2).unwrap(), 456);
        assert!(debugger.read_register(&cpu, 16).is_err());
    }

    #[test]
    fn step_executes_one_instruction() {
        let debugger = Debugger::new();
        let mut cpu = XtensaCpu::new();
        let mut memory = create_memory();

        memory.write_bytes(ROM_BASE, &[0xF0, 0x20, 0x00]).unwrap();

        let result = debugger.step(&mut cpu, &mut memory).unwrap();

        assert_eq!(result.pc_before, ROM_BASE);
        assert_eq!(result.pc_after, ROM_BASE + 3);
        assert_eq!(result.cycles, 1);
    }

    #[test]
    fn breakpoint_matches_current_pc() {
        let mut debugger = Debugger::new();
        let cpu = XtensaCpu::new();

        debugger.add_breakpoint(ROM_BASE);

        assert!(debugger.should_break(&cpu));
    }
}
