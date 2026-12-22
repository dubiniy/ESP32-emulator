const MAX_PROGRAM_SIZE: usize = 64 * 1024;

pub fn assemble(source: &str) -> Result<Vec<u8>, String> {
    let mut program = Vec::new();

    for (index, line) in source.lines().enumerate() {
        let line = line.split(';').next().unwrap().trim();

        if line.is_empty() {
            continue;
        }

        let bytes =
            encode_instruction(line).map_err(|error| format!("Line {}: {}", index + 1, error))?;

        if program.len() + bytes.len() > MAX_PROGRAM_SIZE {
            return Err("Program exceeds ROM size".into());
        }

        program.extend_from_slice(&bytes);
    }

    if program.is_empty() {
        return Err("Program is empty".into());
    }

    Ok(program)
}

fn parse_register(token: &str) -> Result<u32, String> {
    let token_upper = token.to_ascii_uppercase();

    let index = token_upper
        .strip_prefix('R')
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|&value| value < 16)
        .ok_or_else(|| format!("Invalid register: {token}"))?;

    Ok(index)
}

fn parse_offset(token: &str) -> Result<u32, String> {
    let offset = token
        .parse::<i32>()
        .map_err(|_| format!("Invalid offset: {token}"))?;

    if !(-8..=7).contains(&offset) {
        return Err("Offset must be between -8 and 7".into());
    }

    Ok((offset as u32) & 0x0F)
}

fn encode_instruction(line: &str) -> Result<[u8; 3], String> {
    let tokens: Vec<&str> = line
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|token| !token.is_empty())
        .collect();

    let opcode = tokens[0].to_ascii_uppercase();

    let raw = match (opcode.as_str(), &tokens[1..]) {
        ("NOP", []) => 0x0020F0,

        ("ADD", [dst, src1, src2]) => {
            let dst = parse_register(dst)?;
            let src1 = parse_register(src1)?;
            let src2 = parse_register(src2)?;

            0x800000 | (dst << 12) | (src1 << 4) | (src2 << 8)
        }

        ("LOAD32", [data, base, offset]) => {
            let data = parse_register(data)?;
            let base = parse_register(base)?;
            let offset = parse_offset(offset)?;

            6 | (data << 12) | (base << 8) | (offset << 4) | (7 << 16)
        }

        ("STORE32", [data, base, offset]) => {
            let data = parse_register(data)?;
            let base = parse_register(base)?;
            let offset = parse_offset(offset)?;

            6 | (data << 12) | (base << 8) | (offset << 4) | (7 << 16) | (1 << 20)
        }

        _ => {
            return Err(format!("Unknown instruction or invalid operands: {line}"));
        }
    };

    let [a, b, c, _] = raw.to_le_bytes();

    Ok([a, b, c])
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty32_core::{Emulator, RAM_BASE, ROM_BASE};
    use rusty32_protocol::{Command, Event};

    #[test]
    fn assembles_nop() {
        assert_eq!(assemble("NOP").unwrap(), vec![0xF0, 0x20, 0x00]);
    }

    #[test]
    fn assembles_add() {
        assert_eq!(assemble("ADD R3, R1, R2").unwrap(), vec![0x10, 0x32, 0x80]);
    }

    #[test]
    fn assembles_memory_instructions() {
        let source = "
            STORE32 R3, R5, 0
            LOAD32 R4, R5, 0
        ";

        assert_eq!(
            assemble(source).unwrap(),
            vec![0x06, 0x35, 0x17, 0x06, 0x45, 0x07,]
        );
    }

    #[test]
    fn rejects_invalid_register() {
        assert!(assemble("ADD R16, R1, R2").is_err());
    }

    #[test]
    fn rejects_invalid_offset() {
        assert!(assemble("LOAD32 R4, R5, 8").is_err());
    }

    #[test]
    fn rejects_unknown_instruction() {
        assert!(assemble("UNKNOWN R1").is_err());
    }

    #[test]
    fn supports_comments_and_lowercase() {
        assert_eq!(assemble("nop ; comment").unwrap(), vec![0xF0, 0x20, 0x00]);
    }

    #[test]
    fn rejects_empty_program() {
        assert!(assemble("; comment").is_err());
    }

    #[test]
    fn assembled_program_runs_on_emulator() {
        let source = "
            ADD R3, R1, R2
            STORE32 R3, R5, 0
            LOAD32 R4, R5, 0
        ";

        let program = assemble(source).unwrap();

        let mut emulator = Emulator::new();

        emulator.load_program(ROM_BASE, &program).unwrap();

        assert!(matches!(emulator.handle(Command::Start), Event::Started));

        let registers = &mut emulator.cpu_mut().state_mut().registers;

        registers.write(1, 100).unwrap();
        registers.write(2, 50).unwrap();
        registers.write(5, RAM_BASE).unwrap();

        let report = emulator.run_for(3).unwrap();
        let state = emulator.cpu().state();

        assert_eq!(report.instructions_executed, 3);
        assert_eq!(report.pc, ROM_BASE + 9);

        assert_eq!(state.registers.read(3).unwrap(), 150);
        assert_eq!(state.registers.read(4).unwrap(), 150);

        assert_eq!(emulator.memory().read_u32(RAM_BASE).unwrap(), 150);
    }
}
