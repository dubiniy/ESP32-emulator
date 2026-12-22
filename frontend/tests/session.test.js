import test from 'node:test';
import { strict as assert } from 'node:assert';
import { readFile } from 'node:fs/promises';
import { instantiate } from '../src/core.js';
import { createFixture } from '../src/fixture.js';
import { Session, counter, demo, parseWord } from '../src/session.js';

const wasm = await readFile(new URL('../public/rusty32_web.wasm', import.meta.url));
const real = () => instantiate(wasm);
const base = 0x40000000;

for (const [label, create] of [['Rust WASM', real], ['fixture', createFixture]]) {
  test(`${label} / demo, breakpoint, step, resume, reset`, async () => {
    const s = await Session.create(await create());
    assert.equal(s.running, false);
    assert.deepEqual(s.cpu.registers.slice(1, 6), [10, 20, 0, 0, 0x3ffb0000]);
    await s.breakpoint('add_breakpoint', base + 3);
    await s.start();
    await s.advance();
    await s.advance();
    assert.equal(s.state, 'breakpoint');
    assert.equal(s.running, false);
    assert.equal(s.cpu.cycles, 1);
    assert.equal(await s.readRegister(3), 30);
    await s.advance();
    assert.equal(s.cpu.pc, base + 6);
    await s.start();
    await s.advance();
    assert.equal(s.state, 'finished');
    assert.equal(s.cpu.cycles, 3);
    assert.equal(s.cpu.pc, base + 9);
    assert.equal(await s.readRegister(4), 30);
    await s.setPin(39, true);
    assert.deepEqual(s.pins[39], { output: true, level: true });
    await s.reset();
    assert.deepEqual(s.pins[39], { output: false, level: false });
    assert.deepEqual(s.points, [base + 3]);
    assert.equal(s.cpu.cycles, 0);
    assert.equal(await s.readRegister(4), 0);
    await s.breakpoint('remove_breakpoint', base + 3);
    await s.breakpoint('add_breakpoint', base);
    await s.writeRegister(1, 22);
    await s.start();
    assert.equal(s.state, 'breakpoint');
    assert.equal(s.cpu.pc, base);
    await s.start();
    await s.advance();
    assert.equal(await s.readRegister(3), 42);
    await s.pause();
    await s.breakpoint('clear_breakpoints');
    assert.deepEqual(s.points, []);
  });
}

test('async core / ping only until an explicit load', async () => {
  const fixture = createFixture();
  const calls = [];
  const core = { isRunning: fixture.isRunning };
  for (const method of ['command', 'load', 'runOne', 'exception', 'instructionLength']) {
    core[method] = async (...args) => {
      calls.push(method === 'command' ? args[0] : method);
      await Promise.resolve();
      return fixture[method](...args);
    };
  }

  const s = await Session.create(core, null);
  assert.deepEqual(calls, ['ping']);
  assert.equal(s.state, 'empty');
  assert.equal(s.program, null);
  assert.equal(s.cpu, null);
  assert.deepEqual(s.pins, []);
  assert.deepEqual(s.points, []);
  assert.equal(s.running, false);

  await s.load(demo);
  assert.equal(calls[1], 'load');
  assert.equal(s.state, 'ready');
  await s.start();
  assert.equal(s.cpu.cycles, 0);
  await s.advance();
  assert.equal(await s.readRegister(3), 30);
  await s.pause();
  assert.equal(s.running, false);
});

test('Rust WASM / GPIO reads the peripheral even when a write bypasses the UI', async () => {
  const core = await real();
  const s = await Session.create(core);
  assert.equal(s.pins.length, 40);
  assert.ok(s.pins.every(p => !p.output && !p.level));
  core.command('gpio_write', { pin: 0, value: true });
  await s.refresh();
  assert.deepEqual(s.pins[0], { output: true, level: true });
  await s.setPin(39, true);
  await s.setPin(2, true);
  await s.setPin(2, false);
  const { pins } = core.command('gpio_snapshot').gpio_snapshot;
  assert.deepEqual(s.pins, pins);
  assert.deepEqual(pins[2], { output: true, level: false });
  assert.deepEqual(pins.flatMap((p, i) => p.level ? [i] : []), [0, 39]);
  await s.reset();
  assert.ok(core.command('gpio_snapshot').gpio_snapshot.pins.every(p => !p.output && !p.level));
  assert.deepEqual(s.pins, core.command('gpio_snapshot').gpio_snapshot.pins);
});

test('Rust WASM / loop, pause, break again after resume', async () => {
  const s = await Session.create(await real());
  await s.load(counter);
  await s.breakpoint('add_breakpoint', base + 3);
  await s.start();
  await s.advance();
  await s.advance();
  assert.equal(s.state, 'breakpoint');
  await s.start();
  await s.advance();
  await s.pause();
  await s.advance();
  assert.equal(s.cpu.pc, base + 3);
  assert.equal(await s.readRegister(2), 1);
  await s.start();
  for (let i = 0; i < 3; i++) await s.advance();
  assert.equal(s.state, 'breakpoint');
  assert.equal(await s.readRegister(2), 2);
});

test('Rust WASM / command errors, ROM boundary and real CPU exception', async () => {
  const core = await real();
  assert.throws(() => core.command('start'), /No program/);
  const s = await Session.create(core);
  await assert.rejects(s.setPin(40, true), /Invalid GPIO/);
  await assert.rejects(s.readRegister(16), /register/i);
  await assert.rejects(s.load({ bytes: new Uint8Array(0) }), /Пустой/);
  await assert.rejects(s.load({ bytes: new Uint8Array(65537) }), /64/);
  assert.equal(s.program, demo);
  await s.load({ bytes: new Uint8Array(65536) });
  assert.equal(s.endAddress, base + 65536);
  await s.load({ bytes: Uint8Array.of(0xf0, 0x20) });
  await assert.rejects(s.advance(), /Неполная/);
  await s.load({ bytes: Uint8Array.of(0x0e, 0, 0) });
  await s.start();
  await assert.rejects(s.advance(), /IllegalInstruction/);
  assert.equal(s.state, 'fault');
  assert.equal(s.running, false);
  await s.load({ bytes: Uint8Array.of(0xf0, 0x20, 0) });
  await s.advance();
  assert.equal(s.state, 'finished');
});

test('u32 validation and fixture constraints', () => {
  assert.equal(parseWord('0xFFFFFFFF'), 4294967295);
  assert.equal(parseWord(' 42 '), 42);
  for (const bad of ['', '-1', '4294967296', '1e3', '0x1FFFFFFFF', '1.23']) {
    assert.throws(() => parseWord(bad));
  }
  assert.throws(() => createFixture().load(counter.bytes), /тестовом/);
});
