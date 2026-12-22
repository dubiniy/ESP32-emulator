use rusty32_assembler::assemble;
use std::{env, fs, process};

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();

    if args.len() != 3 {
        return Err("Usage: rusty32-assembler <input.asm> <output.bin>".into());
    }

    let input = &args[1];
    let output = &args[2];

    let source = fs::read_to_string(input).map_err(|error| error.to_string())?;

    let program = assemble(&source)?;

    fs::write(output, &program).map_err(|error| error.to_string())?;

    println!("Rusty32 Assembler v0.1.0");
    println!("Input:        {input}");
    println!("Output:       {output}");
    println!("Instructions: {}", program.len() / 3);
    println!("Size:         {} bytes", program.len());

    print!("Machine code: ");

    for byte in &program {
        print!("{byte:02X} ");
    }

    println!("\nAssembly completed successfully.");

    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Error: {error}");
        process::exit(1);
    }
}
