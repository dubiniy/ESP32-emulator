pub mod executor;

pub mod xtensa;

pub use xtensa::XtensaCpu;

pub use executor::{ExecutionError, Executor, Operation};

pub mod decode;

pub use decode::{DecodeError, DecodedInstruction, InstructionDecoder, InstructionWidth};

pub mod registers;
pub mod state;

pub use registers::{RegisterError, RegisterFile};
pub use state::{CpuState, CpuStatus as ArchitecturalCpuStatus, ExceptionCause};

use rusty32_memory::MemoryAccess;
use std::fmt;

// --------------------------------------------------
// CPU ARCHITECTURE
// --------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuArchitecture {
    XtensaLX6,
}

// --------------------------------------------------
// CPU STATUS
// --------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuStatus {
    Running,
    Halted,
    WaitingForInterrupt,
}

// --------------------------------------------------
// CPU SNAPSHOT
// --------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuSnapshot {
    pub architecture: CpuArchitecture,
    pub pc: u32,
    pub cycles: u64,
    pub status: CpuStatus,
}

// --------------------------------------------------
// STEP RESULT
// --------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepResult {
    pub pc_before: u32,
    pub pc_after: u32,
    pub cycles: u32,
    pub status: CpuStatus,
}

// --------------------------------------------------
// CPU ERRORS
// --------------------------------------------------

#[derive(Debug)]
pub enum CpuError {
    Memory(String),
    IllegalInstruction { pc: u32, instruction: u32 },
    InvalidState(String),
}

impl fmt::Display for CpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Memory(message) => {
                write!(f, "CPU memory error: {}", message)
            }

            Self::IllegalInstruction { pc, instruction } => {
                write!(
                    f,
                    "Illegal instruction {:#010X} at PC {:#010X}",
                    instruction, pc
                )
            }

            Self::InvalidState(message) => {
                write!(f, "Invalid CPU state: {}", message)
            }
        }
    }
}

impl std::error::Error for CpuError {}

// --------------------------------------------------
// CPU INTERFACE
// --------------------------------------------------

pub trait Cpu {
    fn architecture(&self) -> CpuArchitecture;

    fn reset(&mut self);

    fn step(&mut self, memory: &mut dyn MemoryAccess) -> Result<StepResult, CpuError>;

    fn snapshot(&self) -> CpuSnapshot;
}

// --------------------------------------------------
// TESTS
// --------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_architecture() {
        let architecture = CpuArchitecture::XtensaLX6;

        assert_eq!(architecture, CpuArchitecture::XtensaLX6);
    }

    #[test]
    fn test_cpu_status() {
        assert_eq!(CpuStatus::Running, CpuStatus::Running);
        assert_ne!(CpuStatus::Running, CpuStatus::Halted);
    }

    #[test]
    fn test_step_result() {
        let result = StepResult {
            pc_before: 0x40000000,
            pc_after: 0x40000003,
            cycles: 1,
            status: CpuStatus::Running,
        };

        assert_eq!(result.pc_before, 0x40000000);
        assert_eq!(result.pc_after, 0x40000003);
        assert_eq!(result.cycles, 1);
    }
}
