//! One emulator per WebAssembly instance. The JS caller writes to INPUT before
//! each command/load and copies the JSON reply before the next operation.

use rusty32_core::{Emulator, ROM_BASE, ROM_SIZE};
use rusty32_cpu::InstructionDecoder;
use rusty32_protocol::{Command, Event};
use serde_json::json;
use std::cell::RefCell;

thread_local! {
    static EMULATOR: RefCell<Emulator> = RefCell::new(Emulator::new());
    static INPUT: RefCell<[u8; ROM_SIZE]> = const { RefCell::new([0; ROM_SIZE]) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn init() {
    EMULATOR.set(Emulator::new());
    OUTPUT.with_borrow_mut(Vec::clear);
}

#[unsafe(no_mangle)]
pub extern "C" fn input_ptr() -> *mut u8 {
    INPUT.with(|input| input.as_ptr().cast())
}

#[unsafe(no_mangle)]
pub extern "C" fn output_ptr() -> *const u8 {
    OUTPUT.with_borrow(Vec::as_ptr)
}

#[unsafe(no_mangle)]
pub extern "C" fn output_len() -> usize {
    OUTPUT.with_borrow(Vec::len)
}

fn reply(value: impl serde::Serialize) {
    OUTPUT.with_borrow_mut(|out| {
        out.clear();
        serde_json::to_writer(out, &value).expect("serializable Rusty32 response");
    });
}

fn error(message: impl ToString) {
    reply(Event::Error {
        message: message.to_string(),
    });
}

fn with_input(len: usize, process: impl FnOnce(&[u8])) {
    INPUT.with_borrow(|input| match input.get(..len) {
        Some(bytes) => process(bytes),
        None => error(format!("Input exceeds {ROM_SIZE} bytes")),
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn command(len: usize) {
    with_input(len, |bytes| match serde_json::from_slice::<Command>(bytes) {
        Ok(cmd) => reply(EMULATOR.with_borrow_mut(|emu| emu.handle(cmd))),
        Err(err) => error(err),
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn load(len: usize) {
    with_input(len, |bytes| {
        // Replace the previous session only after a successful load.
        let mut next = Emulator::new();
        match next.load_program(ROM_BASE, bytes) {
            Ok(info) => {
                EMULATOR.set(next);
                reply(json!({ "address": info.address, "size": info.size }));
            }
            Err(err) => error(err),
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn run_for(count: usize) {
    match EMULATOR.with_borrow_mut(|emu| emu.run_for(count)) {
        Ok(report) => reply(json!({
            "instructions_executed": report.instructions_executed,
            "cycles_executed": report.cycles_executed,
            "pc": report.pc,
            "running": report.running,
            "breakpoint_hit": report.breakpoint_hit,
        })),
        Err(err) => error(err),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn is_running() -> bool {
    EMULATOR.with_borrow(Emulator::is_running)
}

#[unsafe(no_mangle)]
pub extern "C" fn exception() {
    EMULATOR.with_borrow(|emu| {
        let state = emu.cpu().state();
        reply(state.exception_cause.map(|cause| {
            json!({ "cause": format!("{cause:?}"), "pc": state.exception_pc })
        }));
    });
}

// A zero length means the decoder rejected the opcode or could not read it.
#[unsafe(no_mangle)]
pub extern "C" fn instruction_len(address: u32) -> usize {
    EMULATOR.with_borrow(|emu| {
        InstructionDecoder::new()
            .fetch(address, emu.memory())
            .map_or(0, |instruction| instruction.length())
    })
}
