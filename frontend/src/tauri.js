import { invoke } from '@tauri-apps/api/core';
import { checkSize } from './core.js';

const base = 0x40000000;

export class IpcError extends Error {}

// src-tauri does not yet register handlers. Never guess command names or
// take them from a firmware file, URL parameters or other untrusted input.
export function tauriCore(env = import.meta.env) {
  const commandName = env.VITE_TAURI_COMMAND;
  const loadName = env.VITE_TAURI_LOAD;
  const runName = env.VITE_TAURI_RUN_FOR;
  const format = env.VITE_TAURI_FIRMWARE;
  if (!commandName || !loadName || !['raw', 'json'].includes(format)) {
    throw new Error('Tauri обнаружен. Настройте команды и формат прошивки в frontend/.env.local по инструкции в README.');
  }

  let running = false;
  let program;
  async function call(name, args) {
    let timeout;
    try {
      const deadline = new Promise((_, reject) => {
        timeout = setTimeout(() => reject(new Error('Нет ответа от Tauri. Проверьте состояние ядра.')), 10000);
      });
      const response = await Promise.race([invoke(name, args), deadline]);
      if (response?.error) throw new Error(response.error.message);
      return response;
    } catch (error) {
      throw new IpcError('Tauri · ' + (error?.message ?? String(error)));
    } finally {
      clearTimeout(timeout);
    }
  }

  return {
    canRun: Boolean(runName),
    isRunning: () => running,

    async command(type, data) {
      const command = data === undefined ? { type } : { type, data };
      const event = await call(commandName, { command });
      const expected = { start: 'started', pause: 'paused', reset: 'reset' }[type];
      if (expected && event !== expected) throw new IpcError('Tauri · нет подтверждения ' + type);
      if (event === 'started') running = true;
      if (event === 'paused' || event === 'reset') running = false;
      if (type === 'snapshot' && (!Number.isInteger(event?.cpu_snapshot?.pc) ||
        !Number.isInteger(event.cpu_snapshot.cycles) || event.cpu_snapshot.registers?.length !== 16)) {
        throw new IpcError('Tauri · неверный снимок CPU');
      }
      if (type === 'get_breakpoints' && !Array.isArray(event?.breakpoints?.addresses)) {
        throw new IpcError('Tauri · неверный список точек остановки');
      }
      return event;
    },

    async load(bytes) {
      checkSize(bytes.length);
      const payload = format === 'raw' ? bytes : { address: base, bytes: Array.from(bytes) };
      const info = await call(loadName, payload);
      if (info?.address !== base || info.size !== bytes.length) {
        throw new IpcError('Tauri · ядро не подтвердило адрес и размер загруженной программы');
      }
      program = bytes;
      running = false;
      return info;
    },

    async runOne() {
      if (!runName) throw new Error('Tauri · пошаговый режим, run_for не подключён');
      const report = await call(runName, { maxInstructions: 1 });
      if (typeof report?.running !== 'boolean' || typeof report.breakpoint_hit !== 'boolean') {
        throw new IpcError('Tauri · отсутствует отчёт run_for');
      }
      running = report.running;
      return report;
    },

    // Mirror InstructionDecoder::instruction_width for the local bounds check.
    instructionLength(pc) {
      const op0 = program[pc - base] & 15;
      return op0 < 8 ? 3 : op0 < 14 ? 2 : 0;
    },
    // ExceptionCause is not a field of rusty32_protocol::Event::CpuSnapshot.
    exception: () => null,
  };
}
