use rusty32_cpu::{Cpu, XtensaCpu};
use rusty32_debugger::Debugger;
use rusty32_memory::{MemoryBus, MemoryRegion, MemoryType};
use rusty32_peripherals::{GpioMode, PeripheralBus};
use rusty32_protocol::{Command, Event, GpioState};
use std::fmt;

pub const ROM_BASE: u32 = 0x40000000;
pub const ROM_SIZE: usize = 64 * 1024;

pub const RAM_BASE: u32 = 0x3FFB0000;
pub const RAM_SIZE: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramInfo {
    pub address: u32,
    pub size: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunReport {
    pub instructions_executed: usize,
    pub cycles_executed: u64,
    pub pc: u32,
    pub running: bool,
    pub breakpoint_hit: bool,
}

#[derive(Debug)]
pub enum EmulatorError {
    EmptyProgram,
    ProgramNotLoaded,
    Memory(String),
    Cpu(String),
}

impl fmt::Display for EmulatorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyProgram => write!(f, "Program cannot be empty"),
            Self::ProgramNotLoaded => write!(f, "No program has been loaded"),
            Self::Memory(message) => write!(f, "Memory error: {message}"),
            Self::Cpu(message) => write!(f, "CPU error: {message}"),
        }
    }
}

impl std::error::Error for EmulatorError {}

pub struct Emulator {
    running: bool,
    cpu: XtensaCpu,
    memory: MemoryBus,
    peripherals: PeripheralBus,
    debugger: Debugger,
    program: Option<ProgramInfo>,
    program_started: bool,
}

impl Emulator {
    pub fn new() -> Self {
        let mut memory = MemoryBus::new();

        memory
            .map_region(MemoryRegion::new(
                "ESP32 ROM",
                ROM_BASE,
                ROM_SIZE,
                MemoryType::Rom,
            ))
            .expect("Failed to map ESP32 ROM");

        memory
            .map_region(MemoryRegion::new(
                "ESP32 Internal RAM",
                RAM_BASE,
                RAM_SIZE,
                MemoryType::Ram,
            ))
            .expect("Failed to map ESP32 RAM");

        Self {
            program_started: false,
            running: false,
            cpu: XtensaCpu::new(),
            memory,
            peripherals: PeripheralBus::new(),
            debugger: Debugger::new(),
            program: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn cpu(&self) -> &XtensaCpu {
        &self.cpu
    }

    pub fn cpu_mut(&mut self) -> &mut XtensaCpu {
        &mut self.cpu
    }

    pub fn memory(&self) -> &MemoryBus {
        &self.memory
    }

    pub fn memory_mut(&mut self) -> &mut MemoryBus {
        &mut self.memory
    }

    pub fn debugger(&self) -> &Debugger {
        &self.debugger
    }

    pub fn debugger_mut(&mut self) -> &mut Debugger {
        &mut self.debugger
    }

    pub fn peripherals(&self) -> &PeripheralBus {
        &self.peripherals
    }

    pub fn peripherals_mut(&mut self) -> &mut PeripheralBus {
        &mut self.peripherals
    }

    pub fn program_info(&self) -> Option<ProgramInfo> {
        self.program
    }

    pub fn program_loaded(&self) -> bool {
        self.program.is_some()
    }

    pub fn load_program(
        &mut self,
        address: u32,
        bytes: &[u8],
    ) -> Result<ProgramInfo, EmulatorError> {
        if bytes.is_empty() {
            return Err(EmulatorError::EmptyProgram);
        }

        self.memory
            .load_rom(address, bytes)
            .map_err(|error| EmulatorError::Memory(error.to_string()))?;

        let info = ProgramInfo {
            address,
            size: bytes.len(),
        };

        self.program = Some(info);
        self.running = false;
        self.program_started = false;
        Ok(info)
    }

    pub fn start_program(&mut self) -> Result<ProgramInfo, EmulatorError> {
        let info = self.program.ok_or(EmulatorError::ProgramNotLoaded)?;

        self.cpu.reset();
        self.cpu.state_mut().pc = info.address;
        self.running = true;
        self.program_started = true;

        Ok(info)
    }

    pub fn run_for(&mut self, max_instructions: usize) -> Result<RunReport, EmulatorError> {
        if !self.running {
            return Ok(RunReport {
                instructions_executed: 0,
                cycles_executed: 0,
                pc: self.cpu.state().pc,
                running: false,
                breakpoint_hit: false,
            });
        }

        if !self.program_started {
            return Err(EmulatorError::ProgramNotLoaded);
        }

        let initial_cycles = self.cpu.state().cycles;
        let mut instructions_executed = 0;

        for _ in 0..max_instructions {
            if self.debugger.should_break(&self.cpu) {
                self.running = false;

                return Ok(RunReport {
                    instructions_executed,
                    cycles_executed: self.cpu.state().cycles - initial_cycles,
                    pc: self.cpu.state().pc,
                    running: false,
                    breakpoint_hit: true,
                });
            }

            match self.cpu.step(&mut self.memory) {
                Ok(result) => {
                    self.peripherals.tick(result.cycles as u64);
                    instructions_executed += 1;
                }
                Err(error) => {
                    self.running = false;

                    return Err(EmulatorError::Cpu(error.to_string()));
                }
            }
        }

        Ok(RunReport {
            instructions_executed,
            cycles_executed: self.cpu.state().cycles - initial_cycles,
            pc: self.cpu.state().pc,
            running: self.running,
            breakpoint_hit: false,
        })
    }

    pub fn handle(&mut self, command: Command) -> Event {
        match command {
            Command::Ping => Event::Pong,

            Command::Start => {
                if self.program.is_none() {
                    return Event::Error {
                        message: EmulatorError::ProgramNotLoaded.to_string(),
                    };
                }

                if !self.program_started {
                    let info = self.program.unwrap();

                    self.cpu.reset();
                    self.cpu.state_mut().pc = info.address;
                    self.program_started = true;
                } else {
                    self.debugger.resume(self.cpu.state().pc);
                }

                self.running = true;
                Event::Started
            }

            Command::Pause => {
                self.running = false;
                Event::Paused
            }

            Command::Step => {
                if self.running {
                    return Event::Error {
                        message: "Pause before stepping".into(),
                    };
                }

                match self.cpu.step(&mut self.memory) {
                    Ok(result) => {
                        self.peripherals.tick(result.cycles as u64);

                        Event::StepCompleted {
                            cycles: self.cpu.state().cycles,
                        }
                    }

                    Err(error) => Event::Error {
                        message: error.to_string(),
                    },
                }
            }

            Command::Reset => {
                self.running = false;
                self.cpu.reset();
                self.program_started = false;
                self.peripherals.reset();

                Event::Reset
            }

            Command::Snapshot => {
                let snapshot = self.debugger.snapshot(&self.cpu);

                Event::CpuSnapshot {
                    pc: snapshot.pc,
                    cycles: snapshot.cycles,
                    status: format!("{:?}", snapshot.status),
                    registers: snapshot.registers.to_vec(),
                }
            }

            Command::AddBreakpoint { address } => {
                self.debugger.add_breakpoint(address);
                Event::BreakpointAdded { address }
            }

            Command::RemoveBreakpoint { address } => {
                if self.debugger.remove_breakpoint(address) {
                    Event::BreakpointRemoved { address }
                } else {
                    Event::Error {
                        message: format!("Breakpoint not found at 0x{address:08X}"),
                    }
                }
            }

            Command::ClearBreakpoints => {
                self.debugger.clear_breakpoints();
                Event::Breakpoints {
                    addresses: Vec::new(),
                }
            }

            Command::GetBreakpoints => Event::Breakpoints {
                addresses: self.debugger.breakpoints(),
            },

            Command::ReadRegister { index } => {
                match self.debugger.read_register(&self.cpu, index) {
                    Ok(value) => Event::RegisterValue { index, value },
                    Err(error) => Event::Error {
                        message: error.to_string(),
                    },
                }
            }

            Command::WriteRegister { index, value } => {
                match self.debugger.write_register(&mut self.cpu, index, value) {
                    Ok(()) => Event::RegisterUpdated { index, value },
                    Err(error) => Event::Error {
                        message: error.to_string(),
                    },
                }
            }

            Command::GpioSnapshot => {
                let gpio = &self.peripherals.gpio;
                let mut pins = Vec::with_capacity(gpio.pin_count());
                for pin in 0..gpio.pin_count() as u8 {
                    match (gpio.mode(pin), gpio.read(pin)) {
                        (Ok(mode), Ok(level)) => pins.push(GpioState {
                            output: mode == GpioMode::Output,
                            level,
                        }),
                        (Err(error), _) | (_, Err(error)) => {
                            return Event::Error {
                                message: error.to_string(),
                            };
                        }
                    }
                }
                Event::GpioSnapshot { pins }
            }

            Command::GpioWrite { pin, value } => {
                let gpio = &mut self.peripherals.gpio;
                let result = gpio
                    .configure(pin, GpioMode::Output)
                    .and_then(|_| gpio.write(pin, value))
                    .and_then(|_| gpio.read(pin));

                match result {
                    Ok(value) => Event::GpioUpdated { pin, value },
                    Err(error) => Event::Error {
                        message: error.to_string(),
                    },
                }
            }
        }
    }
}

impl Default for Emulator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOP: [u8; 3] = [0xF0, 0x20, 0x00];

    #[test]
    fn emulator_initializes_components() {
        let emulator = Emulator::new();

        assert!(!emulator.is_running());
        assert_eq!(emulator.memory().region_count(), 2);
        assert_eq!(emulator.cpu().state().pc, ROM_BASE);
        assert!(!emulator.program_loaded());
    }

    #[test]
    fn program_loads_into_rom() {
        let mut emulator = Emulator::new();

        let info = emulator.load_program(ROM_BASE, &NOP).unwrap();

        assert_eq!(
            info,
            ProgramInfo {
                address: ROM_BASE,
                size: 3
            }
        );
        assert_eq!(emulator.memory().read_bytes(ROM_BASE, 3).unwrap(), NOP);
        assert!(emulator.program_loaded());
    }

    #[test]
    fn empty_program_is_rejected() {
        let mut emulator = Emulator::new();

        assert!(matches!(
            emulator.load_program(ROM_BASE, &[]),
            Err(EmulatorError::EmptyProgram)
        ));
    }

    #[test]
    fn loading_program_outside_rom_is_rejected() {
        let mut emulator = Emulator::new();

        assert!(emulator.load_program(RAM_BASE, &NOP).is_err());
        assert!(!emulator.program_loaded());
    }

    #[test]
    fn starting_without_program_is_rejected() {
        let mut emulator = Emulator::new();

        assert!(matches!(
            emulator.start_program(),
            Err(EmulatorError::ProgramNotLoaded)
        ));
    }

    #[test]
    fn start_sets_program_counter() {
        let mut emulator = Emulator::new();
        let address = ROM_BASE + 0x100;

        emulator.load_program(address, &NOP).unwrap();
        emulator.start_program().unwrap();

        assert!(emulator.is_running());
        assert_eq!(emulator.cpu().state().pc, address);
        assert_eq!(emulator.cpu().state().cycles, 0);
    }

    #[test]
    fn loaded_nop_executes_from_rom() {
        let mut emulator = Emulator::new();

        emulator.load_program(ROM_BASE, &NOP).unwrap();
        emulator.handle(Command::Start);

        assert!(emulator.is_running());

        emulator.handle(Command::Pause);

        let event = emulator.handle(Command::Step);

        assert!(matches!(event, Event::StepCompleted { cycles: 1 }));
        assert_eq!(emulator.cpu().state().pc, ROM_BASE + 3);
        assert_eq!(emulator.cpu().state().cycles, 1);
    }

    #[test]
    fn start_command_requires_loaded_program() {
        let mut emulator = Emulator::new();

        assert!(matches!(
            emulator.handle(Command::Start),
            Event::Error { .. }
        ));
        assert!(!emulator.is_running());
    }

    #[test]
    fn start_and_pause_work() {
        let mut emulator = Emulator::new();

        emulator.load_program(ROM_BASE, &NOP).unwrap();

        assert!(matches!(emulator.handle(Command::Start), Event::Started));
        assert!(emulator.is_running());

        assert!(matches!(emulator.handle(Command::Pause), Event::Paused));
        assert!(!emulator.is_running());
    }

    #[test]
    fn step_is_rejected_while_running() {
        let mut emulator = Emulator::new();

        emulator.load_program(ROM_BASE, &NOP).unwrap();
        emulator.handle(Command::Start);

        assert!(matches!(
            emulator.handle(Command::Step),
            Event::Error { .. }
        ));
    }

    #[test]
    fn reset_resets_cpu_and_peripherals_but_keeps_program() {
        let mut emulator = Emulator::new();

        emulator.load_program(ROM_BASE, &NOP).unwrap();
        emulator.handle(Command::Start);
        emulator.handle(Command::Pause);
        emulator.handle(Command::Step);
        emulator.handle(Command::GpioWrite {
            pin: 2,
            value: true,
        });

        emulator.handle(Command::Reset);

        assert!(!emulator.is_running());
        assert_eq!(emulator.cpu().state().cycles, 0);
        assert_eq!(emulator.cpu().state().pc, ROM_BASE);
        assert!(!emulator.peripherals().gpio.read(2).unwrap());
        assert!(emulator.program_loaded());
    }

    #[test]
    fn step_is_rejected_while_running_without_program() {
        let mut emulator = Emulator::new();

        emulator.running = true;

        assert!(matches!(
            emulator.handle(Command::Step),
            Event::Error { .. }
        ));
    }

    #[test]
    fn gpio_write_updates_pin() {
        let mut emulator = Emulator::new();

        let event = emulator.handle(Command::GpioWrite {
            pin: 2,
            value: true,
        });

        assert!(matches!(
            event,
            Event::GpioUpdated {
                pin: 2,
                value: true
            }
        ));

        assert!(emulator.peripherals().gpio.read(2).unwrap());
    }

    #[test]
    fn gpio_snapshot_tracks_direction_and_level_independently() {
        let mut emulator = Emulator::new();
        let snapshot = |emu: &mut Emulator| match emu.handle(Command::GpioSnapshot) {
            Event::GpioSnapshot { pins } => pins,
            other => panic!("Expected GPIO snapshot, got {other:?}"),
        };

        for (pin, value) in [(0, true), (2, true), (39, true), (2, false)] {
            emulator.handle(Command::GpioWrite { pin, value });
        }
        let pins = snapshot(&mut emulator);
        assert_eq!(pins.len(), 40);
        assert!(pins[0].output && pins[0].level);
        assert!(pins[2].output && !pins[2].level);
        assert!(pins[39].output && pins[39].level);
        assert!(!pins[1].output && !pins[1].level);

        // An external change must be visible even without a GpioWrite command.
        emulator.peripherals_mut().gpio.write(39, false).unwrap();
        assert!(!snapshot(&mut emulator)[39].level);
        emulator.handle(Command::Reset);
        assert!(snapshot(&mut emulator).iter().all(|p| !p.output && !p.level));
    }

    #[test]
    fn invalid_gpio_pin_returns_error() {
        let mut emulator = Emulator::new();

        let event = emulator.handle(Command::GpioWrite {
            pin: 40,
            value: true,
        });

        assert!(matches!(event, Event::Error { .. }));
    }

    #[test]
    fn snapshot_returns_real_cpu_cycles() {
        let mut emulator = Emulator::new();

        let program = [0xF0, 0x20, 0x00, 0xF0, 0x20, 0x00];

        emulator.load_program(ROM_BASE, &program).unwrap();

        emulator.handle(Command::Step);
        emulator.handle(Command::Step);

        match emulator.handle(Command::Snapshot) {
            Event::CpuSnapshot {
                cycles,
                pc,
                registers,
                ..
            } => {
                assert_eq!(cycles, 2);
                assert_eq!(pc, ROM_BASE + 6);
                assert_eq!(registers.len(), 16);
            }
            _ => panic!("Expected CpuSnapshot event"),
        }
    }

    #[test]
    fn run_for_executes_limited_number_of_instructions() {
        let mut emulator = Emulator::new();

        let program = [0xF0, 0x20, 0x00, 0xF0, 0x20, 0x00, 0xF0, 0x20, 0x00];

        emulator.load_program(ROM_BASE, &program).unwrap();
        emulator.handle(Command::Start);

        let report = emulator.run_for(2).unwrap();

        assert_eq!(report.instructions_executed, 2);
        assert_eq!(report.cycles_executed, 2);
        assert_eq!(report.pc, ROM_BASE + 6);
        assert!(report.running);
    }

    #[test]
    fn pause_and_resume_preserve_program_counter() {
        let mut emulator = Emulator::new();

        let program = [0xF0, 0x20, 0x00, 0xF0, 0x20, 0x00, 0xF0, 0x20, 0x00];

        emulator.load_program(ROM_BASE, &program).unwrap();
        emulator.handle(Command::Start);

        emulator.run_for(1).unwrap();

        let paused_pc = emulator.cpu().state().pc;

        emulator.handle(Command::Pause);
        emulator.handle(Command::Start);

        assert_eq!(emulator.cpu().state().pc, paused_pc);

        emulator.run_for(1).unwrap();

        assert_eq!(emulator.cpu().state().pc, paused_pc + 3);
    }

    #[test]
    fn run_for_does_nothing_when_paused() {
        let mut emulator = Emulator::new();

        emulator
            .load_program(ROM_BASE, &[0xF0, 0x20, 0x00])
            .unwrap();

        let report = emulator.run_for(10).unwrap();

        assert_eq!(report.instructions_executed, 0);
        assert_eq!(report.cycles_executed, 0);
        assert!(!report.running);
    }

    #[test]
    fn start_without_program_is_rejected() {
        let mut emulator = Emulator::new();

        assert!(matches!(
            emulator.handle(Command::Start),
            Event::Error { .. }
        ));

        assert!(!emulator.is_running());
    }

    #[test]
    fn breakpoint_stops_before_instruction() {
        let mut emulator = Emulator::new();
        let program = [0xF0, 0x20, 0x00, 0xF0, 0x20, 0x00];

        emulator.load_program(ROM_BASE, &program).unwrap();
        emulator.debugger_mut().add_breakpoint(ROM_BASE);
        emulator.handle(Command::Start);

        let report = emulator.run_for(2).unwrap();

        assert_eq!(report.instructions_executed, 0);
        assert_eq!(report.cycles_executed, 0);
        assert_eq!(report.pc, ROM_BASE);
        assert!(report.breakpoint_hit);
        assert!(!report.running);
        assert_eq!(emulator.cpu().state().cycles, 0);
    }

    #[test]
    fn resume_skips_breakpoint_once() {
        let mut emulator = Emulator::new();
        let program = [0xF0, 0x20, 0x00, 0xF0, 0x20, 0x00];

        emulator.load_program(ROM_BASE, &program).unwrap();
        emulator.debugger_mut().add_breakpoint(ROM_BASE);
        emulator.handle(Command::Start);

        let first = emulator.run_for(2).unwrap();
        assert!(first.breakpoint_hit);

        assert!(matches!(emulator.handle(Command::Start), Event::Started));

        let resumed = emulator.run_for(1).unwrap();

        assert!(!resumed.breakpoint_hit);
        assert_eq!(resumed.instructions_executed, 1);
        assert_eq!(resumed.pc, ROM_BASE + 3);
        assert_eq!(resumed.cycles_executed, 1);
    }

    #[test]
    fn breakpoint_triggers_again_when_address_is_visited() {
        let mut emulator = Emulator::new();
        let program = [0xF0, 0x20, 0x00, 0xF0, 0x20, 0x00];

        emulator.load_program(ROM_BASE, &program).unwrap();
        emulator.debugger_mut().add_breakpoint(ROM_BASE);
        emulator.handle(Command::Start);

        assert!(emulator.run_for(1).unwrap().breakpoint_hit);

        emulator.handle(Command::Start);
        let resumed = emulator.run_for(1).unwrap();
        assert!(!resumed.breakpoint_hit);

        // Имитируем возврат исполнения на адрес breakpoint.
        emulator.cpu_mut().state_mut().pc = ROM_BASE;

        let repeated = emulator.run_for(1).unwrap();

        assert!(repeated.breakpoint_hit);
        assert_eq!(repeated.instructions_executed, 0);
        assert_eq!(repeated.pc, ROM_BASE);
    }
}
