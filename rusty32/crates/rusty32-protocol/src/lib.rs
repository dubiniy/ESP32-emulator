use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Command {
    Ping,
    Start,
    Pause,
    Step,
    Reset,
    Snapshot,

    GpioWrite { pin: u8, value: bool },
    GpioSnapshot,

    AddBreakpoint { address: u32 },
    RemoveBreakpoint { address: u32 },
    ClearBreakpoints,
    GetBreakpoints,

    ReadRegister { index: usize },
    WriteRegister { index: usize, value: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpioState {
    pub output: bool,
    pub level: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Pong,
    Started,
    Paused,
    Reset,

    StepCompleted {
        cycles: u64,
    },

    GpioUpdated {
        pin: u8,
        value: bool,
    },

    GpioSnapshot {
        // The pin number is the index in this array.
        pins: Vec<GpioState>,
    },

    BreakpointAdded {
        address: u32,
    },
    BreakpointRemoved {
        address: u32,
    },
    Breakpoints {
        addresses: Vec<u32>,
    },

    RegisterValue {
        index: usize,
        value: u32,
    },
    RegisterUpdated {
        index: usize,
        value: u32,
    },

    CpuSnapshot {
        pc: u32,
        cycles: u64,
        status: String,
        registers: Vec<u32>,
    },

    Error {
        message: String,
    },
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_serialization_roundtrip() {
        let command = Command::AddBreakpoint {
            address: 0x40000010,
        };

        let json = serde_json::to_string(&command).unwrap();
        let decoded: Command = serde_json::from_str(&json).unwrap();

        match decoded {
            Command::AddBreakpoint { address } => {
                assert_eq!(address, 0x40000010);
            }
            _ => panic!("Unexpected command"),
        }
    }

    #[test]
    fn register_command_serialization_roundtrip() {
        let command = Command::WriteRegister {
            index: 3,
            value: 42,
        };

        let json = serde_json::to_string(&command).unwrap();
        let decoded: Command = serde_json::from_str(&json).unwrap();

        match decoded {
            Command::WriteRegister { index, value } => {
                assert_eq!(index, 3);
                assert_eq!(value, 42);
            }
            _ => panic!("Unexpected command"),
        }
    }

    #[test]
    fn snapshot_event_serialization_roundtrip() {
        let event = Event::CpuSnapshot {
            pc: 0x40000000,
            cycles: 12,
            status: "Running".to_string(),
            registers: vec![0; 16],
        };

        let json = serde_json::to_string(&event).unwrap();
        let decoded: Event = serde_json::from_str(&json).unwrap();

        match decoded {
            Event::CpuSnapshot {
                pc,
                cycles,
                status,
                registers,
            } => {
                assert_eq!(pc, 0x40000000);
                assert_eq!(cycles, 12);
                assert_eq!(status, "Running");
                assert_eq!(registers.len(), 16);
            }
            _ => panic!("Unexpected event"),
        }
    }

    #[test]
    fn breakpoint_event_serialization_roundtrip() {
        let event = Event::Breakpoints {
            addresses: vec![0x40000000, 0x40000010],
        };

        let json = serde_json::to_string(&event).unwrap();
        let decoded: Event = serde_json::from_str(&json).unwrap();

        match decoded {
            Event::Breakpoints { addresses } => {
                assert_eq!(addresses, vec![0x40000000, 0x40000010]);
            }
            _ => panic!("Unexpected event"),
        }
    }
}
