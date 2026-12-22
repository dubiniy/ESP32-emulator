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
    this.state = 'empty';
    this.program = null;
    this.cpu = null;
    this.pins = [];
    this.points = [];
    this.core = core;
  }

  static async create(core, initialProgram = demo) {
    if (await core.command('ping') !== 'pong') throw new Error('Ядро не ответило на ping.');
    const session = new Session(core);
    if (initialProgram !== null) await session.load(initialProgram);
    return session;
  }

  async load(program) {
    checkSize(program.bytes.length);
    const info = await this.core.load(program.bytes);
    this.program = program;
    this.startAddress = info.address;
    this.endAddress = info.address + info.size;
    await this.prepare();
  }

  async reset() {
    await this.core.command('reset');
    await this.prepare();
  }

  async prepare() {
    // The first Start resets the CPU. Prime it before allowing register edits
    // or a Step, otherwise the next Start would discard them.
    await this.core.command('start');
    await this.core.command('pause');
    for (const [index, value] of this.program.inputs ?? []) {
      await this.core.command('write_register', { index, value });
    }
    this.pins = [];
    this.state = 'ready';
    await this.refresh();
  }

  async refresh() {
    this.cpu = (await this.core.command('snapshot')).cpu_snapshot;
    this.points = (await this.core.command('get_breakpoints')).breakpoints.addresses;
    await this.refreshPins();
  }

  get running() { return this.core.isRunning(); }

  async start() {
    // Start after Pause skips a breakpoint at the current PC once. Honour
    // the initial breakpoint before asking the debugger to resume.
    if (this.state === 'ready' && this.points.includes(this.cpu.pc)) {
      this.state = 'breakpoint';
      return;
    }
    await this.core.command('start');
    this.state = 'running';
  }

  async pause() {
    await this.core.command('pause');
    this.state = 'paused';
  }

  async advance() {
    try {
      const { pc } = this.cpu;
      if (pc < this.startAddress || pc >= this.endAddress) throw new Error('PC вне программы.');
      const len = await this.core.instructionLength(pc);
      if (pc + len > this.endAddress) throw new Error(`Неполная инструкция по адресу ${hex(pc)}.`);
      if (this.running) {
        const report = await this.core.runOne();
        if (report.breakpoint_hit) this.state = 'breakpoint';
        else if (!report.running) this.state = 'paused';
      } else {
        await this.core.command('step');
        this.state = 'paused';
      }

      this.cpu = (await this.core.command('snapshot')).cpu_snapshot;
      await this.refreshPins();
      const fault = await this.core.exception();
      if (fault) throw new Error(`Исключение CPU · ${fault.cause} · ${hex(fault.pc)}`);
      // The core has no end-of-file event and would run into the rest of ROM.
      if (this.cpu.pc === this.endAddress) {
        if (this.running) await this.pause();
        this.state = 'finished';
      } else if (this.cpu.pc < this.startAddress || this.cpu.pc > this.endAddress) {
        throw new Error(`Выход за границы программы · PC ${hex(this.cpu.pc)}`);
      }
    } catch (error) {
      // A failed IPC call can also make follow-up requests fail.
      if (this.running) await this.pause().catch(() => {});
      this.state = 'fault';
      await this.refresh().catch(() => {});
      throw error;
    }
  }

  async refreshPins() {
    const { gpio_snapshot } = await this.core.command('gpio_snapshot');
    const pins = gpio_snapshot?.pins;
    if (!Array.isArray(pins) || pins.length !== 40 ||
        pins.some(p => typeof p?.level !== 'boolean' || typeof p.output !== 'boolean')) {
      throw new Error('Ядро вернуло некорректное состояние GPIO');
    }
    this.pins = pins;
  }

  async setPin(pin, value) {
    const { gpio_updated } = await this.core.command('gpio_write', { pin, value });
    await this.refreshPins();
    const actual = this.pins[pin];
    if (gpio_updated?.pin !== pin || gpio_updated.value !== value ||
        !actual?.output || actual.level !== value) {
      throw new Error(`Ядро не подтвердило запись в GPIO ${pin}`);
    }
  }

  async readRegister(index) {
    return (await this.core.command('read_register', { index })).register_value.value;
  }

  async writeRegister(index, value) {
    await this.core.command('write_register', { index, value });
    await this.refresh();
  }

  async breakpoint(action, address) {
    await this.core.command(action, address === undefined ? undefined : { address });
    await this.refresh();
  }
}
