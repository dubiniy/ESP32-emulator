export const ROM_SIZE = 65536;

export function checkSize(size) {
  if (!size) throw new Error('Пустой файл. Выберите программу с кодом Rusty32.');
  if (size > ROM_SIZE) throw new Error('Файл больше 64 КиБ и не помещается в ROM.');
}

export async function connect(url) {
  let response;
  try {
    response = await fetch(url, { cache: 'no-store', signal: AbortSignal.timeout(8000) });
  } catch {
    throw new Error('Нет ответа от источника WebAssembly. Проверьте адрес и доступность модуля.');
  }
  if (!response.ok) throw new Error(`Не удалось получить модуль ядра (HTTP ${response.status}).`);
  return instantiate(await response.arrayBuffer());
}

export async function instantiate(bytes) {
  let wasm;
  try {
    const { instance } = await WebAssembly.instantiate(bytes);
    wasm = instance.exports;
    wasm.init();
    for (const name of ['command', 'input_ptr', 'output_ptr', 'output_len', 'load',
      'run_for', 'is_running', 'exception', 'instruction_len']) {
      if (typeof wasm[name] !== 'function') throw new Error(name);
    }
  } catch {
    throw new Error('Модуль Rusty32 не найден или несовместим. Соберите ядро или проверьте URL.');
  }

  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  // Calls into Rust can grow memory, so never reuse views across calls.
  function call(method, arg) {
    wasm[method](arg);
    const ptr = wasm.output_ptr();
    const length = wasm.output_len();
    const result = JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, ptr, length)));
    if (result?.error) throw new Error(result.error.message);
    return result;
  }

  function send(method, data) {
    checkSize(data.length);
    const ptr = wasm.input_ptr();
    new Uint8Array(wasm.memory.buffer, ptr, data.length).set(data);
    return call(method, data.length);
  }

  return {
    command: (type, data) => send('command', encoder.encode(JSON.stringify({ type, data }))),
    load: bytes => send('load', bytes),
    runOne: () => call('run_for', 1),
    isRunning: () => Boolean(wasm.is_running()),
    exception: () => call('exception'),
    instructionLength: address => wasm.instruction_len(address),
  };
}
