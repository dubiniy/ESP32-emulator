import test, { afterEach, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { instantiate } from '../src/core.js';
import { Session, demo } from '../src/session.js';
import { tauriCore } from '../src/tauri.js';

const env = {
  VITE_TAURI_COMMAND: 'test_command',
  VITE_TAURI_LOAD: 'test_load',
  VITE_TAURI_RUN_FOR: 'test_run',
  VITE_TAURI_FIRMWARE: 'raw',
};

beforeEach(() => { globalThis.window = {}; });
afterEach(() => {
  clearMocks();
  delete globalThis.window;
});

test('Tauri / no implicit handler names or firmware format', () => {
  assert.throws(() => tauriCore({}), /Tauri/);
  assert.throws(() => tauriCore({ ...env, VITE_TAURI_FIRMWARE: '' }), /Tauri/);
});

// Only IPC is mocked. Execute the bytes and Rusty32 commands in the WASM core.
for (const format of ['raw', 'json']) {
  test('Tauri mock IPC / explicit load, commands and run_for / ' + format, async () => {
    const wasm = await instantiate(await readFile(new URL('../public/rusty32_web.wasm', import.meta.url)));
    const calls = [];
    mockIPC((name, args) => {
      calls.push([name, args]);
      switch (name) {
        case 'test_command': return wasm.command(args.command.type, args.command.data);
        case 'test_load': {
          const json = { address: 0x40000000, bytes: [...demo.bytes] };
          assert.deepEqual(args, format === 'raw' ? demo.bytes : json);
          return wasm.load(format === 'raw' ? args : Uint8Array.from(args.bytes));
        }
        case 'test_run':
          assert.deepEqual(args, { maxInstructions: 1 });
          return wasm.runOne();
        default: assert.fail(name);
      }
    });
    const core = tauriCore({ ...env, VITE_TAURI_FIRMWARE: format });
    const s = await Session.create(core, null);
    assert.deepEqual(calls, [['test_command', { command: { type: 'ping' } }]]);
    assert.equal(s.program, null);
    await s.load(demo);
    assert.equal(calls[1][0], 'test_load');
    assert.equal(core.canRun, true);
    await s.start();
    for (let i = 0; i < 3; i++) await s.advance();
    assert.equal(calls.filter(([name]) => name === 'test_run').length, 3);
    assert.equal(s.state, 'finished');
    assert.equal(s.running, false);
    assert.equal(await s.readRegister(4), 30);
    assert.deepEqual(calls.at(-1), ['test_command', {
      command: { type: 'read_register', data: { index: 4 } },
    }]);
  });
}

test('Tauri / step only without a run handler', async () => {
  const core = tauriCore({ ...env, VITE_TAURI_RUN_FOR: '' });
  mockIPC((name, args) => {
    assert.equal(name, 'test_command');
    assert.deepEqual(args, { command: { type: 'step' } });
    return { step_completed: { cycles: 1 } };
  });
  assert.equal(core.canRun, false);
  assert.deepEqual(await core.command('step'), { step_completed: { cycles: 1 } });
  await assert.rejects(core.runOne(), /run_for/);
});

test('Tauri / surface IPC failures, Rust errors and invalid replies', async () => {
  const core = tauriCore(env);
  mockIPC(() => Promise.reject('offline'));
  await assert.rejects(Session.create(core, null), /Tauri.*offline/);
  mockIPC(() => ({ error: { message: 'denied' } }));
  await assert.rejects(core.command('start'), /Tauri.*denied/);
  assert.equal(core.isRunning(), false);
  mockIPC(() => ({}));
  await assert.rejects(core.load(demo.bytes), /Tauri/);
  await assert.rejects(core.command('snapshot'), /Tauri/);
  await assert.rejects(core.runOne(), /Tauri/);
});
