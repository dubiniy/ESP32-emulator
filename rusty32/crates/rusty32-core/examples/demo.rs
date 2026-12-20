use rusty32_core::{Emulator, RAM_BASE, ROM_BASE};
use rusty32_protocol::Command;
use std::error::Error;

const DEMO_PROGRAM: [u8; 9] = [
    // ADD R3, R1, R2: R3 = R1 + R2
    0x10, 0x32, 0x80, // STORE32 R3, [R5]
    0x06, 0x35, 0x17, // LOAD32 R4, [R5]
    0x06, 0x45, 0x07,
];

fn main() -> Result<(), Box<dyn Error>> {
    println!("================================");
    println!("       Rusty32 Console Demo");
    println!("================================");

    let mut emulator = Emulator::new();

    let program = emulator.load_program(ROM_BASE, &DEMO_PROGRAM)?;

    println!("\n[LOAD]");
    println!("Program address: 0x{:08X}", program.address);
    println!("Program size:    {} bytes", program.size);

    emulator.handle(Command::Start);

    // Подготавливаем входные значения после сброса CPU.
    emulator.cpu_mut().state_mut().registers.write(1, 10)?;
    emulator.cpu_mut().state_mut().registers.write(2, 20)?;
    emulator
        .cpu_mut()
        .state_mut()
        .registers
        .write(5, RAM_BASE)?;

    println!("\n[CPU]");
    println!("R1 = 10");
    println!("R2 = 20");
    println!("RAM address = 0x{:08X}", RAM_BASE);

    let report = emulator.run_for(3)?;

    println!("\n[EXECUTION]");
    println!("Instructions: {}", report.instructions_executed);
    println!("Cycles:       {}", report.cycles_executed);
    println!("PC:           0x{:08X}", report.pc);

    println!("\n[REGISTERS]");
    println!(
        "R3 (ADD result): {}",
        emulator.cpu().state().registers.read(3)?
    );
    println!(
        "R4 (LOAD result): {}",
        emulator.cpu().state().registers.read(4)?
    );

    println!("\n[MEMORY]");
    let stored_value = emulator.memory().read_u32(RAM_BASE)?;
    println!("RAM[0x{:08X}] = {}", RAM_BASE, stored_value);

    emulator.handle(Command::Pause);

    println!("\n[SUMMARY]");
    println!("Expected result: 30");
    println!("Actual result:   {}", stored_value);
    println!("Total cycles:    {}", emulator.cpu().state().cycles);
    println!("Final PC:        0x{:08X}", emulator.cpu().state().pc);

    if stored_value != 30 {
        return Err("Demo result does not match expected value".into());
    }

    println!("\nDemo completed successfully.");

    Ok(())
}
