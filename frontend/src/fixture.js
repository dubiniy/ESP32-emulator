// Offline test data for the three instructions in rusty32-core/examples/demo.rs.
// Never run user programs here or silently replace a failed WASM session.
const demo = [0x10, 0x32, 0x80, 0x06, 0x35, 0x17, 0x06, 0x45, 0x07];
const base = 0x40000000;

function uint(value, max = 0xffffffff) {
  if (!Number.isInteger(value) || value < 0 || value > max) {
    throw new Error('Значение вне допустимого диапазона');
  }
  return value;
}

export function createFixture() {
  const registers = new Uint32Array(16);
  const ram = new DataView(new ArrayBuffer(65536));
  const points = new Set();
  const pins = Array.from({ length: 40 }, () => ({ output: false, level: false }));
  let loaded = false;
  let running = false;
  let started = false;
  let skipOnce = null;
  let cycles = 0;
  let pc = base;

  function reset() {
    running = started = false;
    registers.fill(0);
    pins.fill({ output: false, level: false });
    pc = base;
    cycles = 0;
    skipOnce = null;
  }

  function execute() {
    if (!loaded || cycles >= 3) throw new Error('Нет следующей тестовой инструкции');
    const offset = registers[5] - 0x3ffb0000;
    if (cycles !== 0 && (offset < 0 || offset > ram.byteLength - 4)) {
      running = false;
      throw new Error('R5 указывает за пределы тестовой RAM');
    }
    if (cycles === 0) registers[3] = registers[1] + registers[2];
    if (cycles === 1) ram.setUint32(offset, registers[3], true);
    if (cycles === 2) registers[4] = ram.getUint32(offset, true);
    cycles++;
    pc += 3;
  }

  function command(type, { index, value, address, pin } = {}) {
    switch (type) {
      case 'ping': return 'pong';
      case 'start':
        if (!loaded) throw new Error('Программа не загружена');
        if (!started) reset();
        else if (points.has(pc)) skipOnce = pc;
        started = running = true;
        return 'started';
      case 'pause':
        running = false;
        return 'paused';
      case 'reset':
        reset();
        return 'reset';
      case 'step':
        if (running) throw new Error('Сначала поставьте эмуляцию на паузу');
        execute();
        return { step_completed: { cycles } };
      case 'snapshot':
        return { cpu_snapshot: { pc, cycles, status: 'Running', registers: [...registers] } };
      case 'read_register':
        return { register_value: { index, value: registers[uint(index, 15)] } };
      case 'write_register':
        registers[uint(index, 15)] = uint(value);
        return { register_updated: { index, value } };
      case 'gpio_snapshot':
        return { gpio_snapshot: { pins: pins.slice() } };
      case 'gpio_write':
        if (typeof value !== 'boolean') throw new Error('Ожидается логическое значение');
        pins[uint(pin, 39)] = { output: true, level: value };
        return { gpio_updated: { pin, value } };
      case 'add_breakpoint':
        points.add(uint(address));
        return { breakpoint_added: { address } };
      case 'remove_breakpoint':
        if (!points.delete(address)) throw new Error('Точка остановки не найдена');
        return { breakpoint_removed: { address } };
      case 'clear_breakpoints':
        points.clear();
        skipOnce = null;
        return { breakpoints: { addresses: [] } };
      case 'get_breakpoints':
        return { breakpoints: { addresses: [...points].sort((a, b) => a - b) } };
      default:
        throw new Error('Команда недоступна в тестовом режиме');
    }
  }

  return {
    command,
    load(bytes) {
      if (bytes.length !== demo.length || demo.some((b, i) => bytes[i] !== b)) {
        throw new Error('В тестовом режиме доступна только встроенная демопрограмма');
      }
      reset();
      loaded = true;
      points.clear();
      new Uint8Array(ram.buffer).fill(0);
      return { address: base, size: demo.length };
    },
    runOne() {
      const hit = running && points.has(pc) && skipOnce !== pc;
      if (hit) running = false;
      if (running) {
        skipOnce = null;
        execute();
      }
      const count = running ? 1 : 0;
      return {
        instructions_executed: count, cycles_executed: count,
        pc, running, breakpoint_hit: hit,
      };
    },
    isRunning: () => running,
    exception: () => null,
    instructionLength: () => 3,
  };
}
