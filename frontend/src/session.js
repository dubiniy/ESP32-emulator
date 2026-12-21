import { checkSize } from './core.js';

export const demo = {
  name: 'demo.bin',
  // rusty32-core/examples/demo.rs: ADD, STORE32, LOAD32
  bytes: Uint8Array.of(0x10, 0x32, 0x80, 0x06, 0x35, 0x17, 0x06, 0x45, 0x07),
  inputs: [[1, 10], [2, 20], [5, 0x3ffb0000]],
};

export const counter = {
  name: 'counter.bin',
  // EQ R1,R0,R0 ; ADD R2,R2,R1 ; JUMP -6
  bytes: Uint8Array.of(0x06, 0x10, 0x01, 0x10, 0x22, 0x80, 0x87, 0xfe, 0xff),
};

export function hex(value) {
  return '0x' + value.toString(16).toUpperCase().padStart(8, '0');
}

export function parseWord(input) {
  const text = input.trim();
  if (!/^(?:0x[\da-f]{1,8}|\d+)$/i.test(text) || Number(text) > 0xffffffff) {
    throw new Error('Введите число от 0 до 4294967295 или HEX с префиксом 0x.');
  }
  return Number(text);
}

export class Session {
  constructor(core) {
    if (core.command('ping') !== 'pong') throw new Error('Ядро не ответило на ping.');
    this.core = core;
    this.load(demo);
  }

  load(program) {
    checkSize(program.bytes.length);
    const info = this.core.load(program.bytes);
    this.program = program;
    this.startAddress = info.address;
    this.endAddress = info.address + info.size;
    this.prepare();
  }

  reset() {
    this.core.command('reset');
    this.prepare();
  }

  prepare() {
    // The first Start resets the CPU. Prime it before allowing register edits
    // or a Step, otherwise the next Start would discard them.
    this.core.command('start');
    this.core.command('pause');
    for (const [index, value] of this.program.inputs ?? []) {
      this.core.command('write_register', { index, value });
    }
    this.pins = Array(40).fill(false);
    this.state = 'ready';
    this.refresh();
  }

  refresh() {
    this.cpu = this.core.command('snapshot').cpu_snapshot;
    this.points = this.core.command('get_breakpoints').breakpoints.addresses;
  }

  get running() { return this.core.isRunning(); }

  start() {
    // Start after Pause skips a breakpoint at the current PC once. Honour
    // the initial breakpoint before asking the debugger to resume.
    if (this.state === 'ready' && this.points.includes(this.cpu.pc)) {
      this.state = 'breakpoint';
      return;
    }
    this.core.command('start');
    this.state = 'running';
  }

  pause() {
    this.core.command('pause');
    this.state = 'paused';
  }

  advance() {
    try {
      const { pc } = this.cpu;
      if (pc < this.startAddress || pc >= this.endAddress) throw new Error('PC вне программы.');
      const len = this.core.instructionLength(pc);
      if (pc + len > this.endAddress) throw new Error(`Неполная инструкция по адресу ${hex(pc)}.`);
      if (this.running) {
        const report = this.core.runOne();
        if (report.breakpoint_hit) this.state = 'breakpoint';
      } else {
        this.core.command('step');
        this.state = 'paused';
      }

      this.cpu = this.core.command('snapshot').cpu_snapshot;
      const fault = this.core.exception();
      if (fault) throw new Error(`Исключение CPU · ${fault.cause} · ${hex(fault.pc)}`);
      // The core has no end-of-file event and would run into the rest of ROM.
      if (this.cpu.pc === this.endAddress) {
        if (this.running) this.pause();
        this.state = 'finished';
      } else if (this.cpu.pc < this.startAddress || this.cpu.pc > this.endAddress) {
        throw new Error(`Выход за границы программы · PC ${hex(this.cpu.pc)}`);
      }
    } catch (error) {
      if (this.running) this.pause();
      this.state = 'fault';
      this.refresh();
      throw error;
    }
  }

  setPin(pin, value) {
    const { gpio_updated: update } = this.core.command('gpio_write', { pin, value });
    this.pins[update.pin] = update.value;
  }

  readRegister(index) {
    return this.core.command('read_register', { index }).register_value.value;
  }

  writeRegister(index, value) {
    this.core.command('write_register', { index, value });
    this.refresh();
  }

  breakpoint(action, address) {
    this.core.command(action, address === undefined ? undefined : { address });
    this.refresh();
  }
}
