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
    const s = new Session(await create());
    assert.equal(s.running, false);
    assert.deepEqual(s.cpu.registers.slice(1, 6), [10, 20, 0, 0, 0x3ffb0000]);
    s.breakpoint('add_breakpoint', base + 3);
    s.start();
    s.advance();
    s.advance();
    assert.equal(s.state, 'breakpoint');
    assert.equal(s.running, false);
    assert.equal(s.cpu.cycles, 1);
    assert.equal(s.readRegister(3), 30);
    s.advance();
    assert.equal(s.cpu.pc, base + 6);
    s.start();
    s.advance();
    assert.equal(s.state, 'finished');
    assert.equal(s.cpu.cycles, 3);
    assert.equal(s.cpu.pc, base + 9);
    assert.equal(s.readRegister(4), 30);
    s.setPin(39, true);
    assert.equal(s.pins[39], true);
    s.reset();
    assert.equal(s.pins[39], false);
    assert.deepEqual(s.points, [base + 3]);
    assert.equal(s.cpu.cycles, 0);
    assert.equal(s.readRegister(4), 0);
    s.breakpoint('remove_breakpoint', base + 3);
    s.breakpoint('add_breakpoint', base);
    s.writeRegister(1, 22);
    s.start();
    assert.equal(s.state, 'breakpoint');
    assert.equal(s.cpu.pc, base);
    s.start();
    s.advance();
    assert.equal(s.readRegister(3), 42);
    s.pause();
    s.breakpoint('clear_breakpoints');
    assert.deepEqual(s.points, []);
  });
}

test('Rust WASM / loop, pause, break again after resume', async () => {
  const s = new Session(await real());
  s.load(counter);
  s.breakpoint('add_breakpoint', base + 3);
  s.start();
  s.advance();
  s.advance();
  assert.equal(s.state, 'breakpoint');
  s.start();
  s.advance();
  s.pause();
  s.advance();
  assert.equal(s.cpu.pc, base + 3);
  assert.equal(s.readRegister(2), 1);
  s.start();
  for (let i = 0; i < 3; i++) s.advance();
  assert.equal(s.state, 'breakpoint');
  assert.equal(s.readRegister(2), 2);
});

test('Rust WASM / command errors, ROM boundary and real CPU exception', async () => {
  const core = await real();
  assert.throws(() => core.command('start'), /No program/);
  const s = new Session(core);
  assert.throws(() => s.setPin(40, true), /Invalid GPIO/);
  assert.throws(() => s.readRegister(16), /register/i);
  assert.throws(() => s.load({ bytes: new Uint8Array(0) }), /Пустой/);
  assert.throws(() => s.load({ bytes: new Uint8Array(65537) }), /64/);
  assert.equal(s.program, demo);
  s.load({ bytes: new Uint8Array(65536) });
  assert.equal(s.endAddress, base + 65536);
  s.load({ bytes: Uint8Array.of(0xf0, 0x20) });
  assert.throws(() => s.advance(), /Неполная/);
  s.load({ bytes: Uint8Array.of(0x0e, 0, 0) });
  s.start();
  assert.throws(() => s.advance(), /IllegalInstruction/);
  assert.equal(s.state, 'fault');
  assert.equal(s.running, false);
  s.load({ bytes: Uint8Array.of(0xf0, 0x20, 0) });
  s.advance();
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
