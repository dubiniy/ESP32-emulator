import '@fontsource-variable/inter/wght.css';
import '@fontsource/jetbrains-mono/500.css';
import './style.css';
import {
  createIcons, Play, Pause, StepForward, RotateCcw, Upload, FileCode2, ChevronDown,
  Settings, CircleHelp, Cpu, Trash2, Download, Maximize2, Minimize2, RefreshCw, X,
  Gauge, Plus, Binary, SquareTerminal,
} from 'lucide';
import { connect, checkSize } from './core.js';
import { Session, demo, counter, hex, parseWord } from './session.js';
import { createFixture } from './fixture.js';
import { isTauri } from '@tauri-apps/api/core';
import { IpcError, tauriCore } from './tauri.js';

const $ = selector => document.querySelector(selector);
const all = selector => document.querySelectorAll(selector);
const on = (selector, action) => { $(selector).onclick = action; };
const icons = { Play, Pause, StepForward, RotateCcw, Upload, FileCode2, ChevronDown,
  Settings, CircleHelp, Cpu, Trash2, Download, Maximize2, Minimize2, RefreshCw, X,
  Gauge, Plus, Binary, SquareTerminal };
const drawIcons = () => createIcons({ icons, attrs: { 'aria-hidden': 'true' } });

const desktop = isTauri() || import.meta.env.MODE === 'tauri';
let session;
let pending = Promise.resolve();
let busy = false;
let lastPin;
const pinHint = $('#pin-hint').textContent;
let testing = false;
let loading = false;
let decimal = false;
let timer;
let editIndex;
const embedded = $('#embedded-core')?.textContent;
const defaultUrl = embedded ? 'embedded:rusty32' : import.meta.env.VITE_CORE_URL || '/rusty32_web.wasm';
let url = defaultUrl;

const labels = {
  empty: 'Выберите программу', ready: 'Готов', paused: 'Пауза', running: 'Выполняется', finished: 'Завершено',
  breakpoint: 'Точка остановки', fault: 'Ошибка CPU', offline: 'Нет связи', loading: 'Загрузка…',
};

const events = [];
const kinds = { system: 'SYS', cpu: 'CPU', gpio: 'GPIO', error: 'ERR' };
const clock = new Intl.DateTimeFormat('ru', { timeStyle: 'medium' });

function log(kind, text) {
  events.push({ time: clock.format(new Date()), kind, text });
  if (events.length > 500) events.shift();
  showLog();
}

function filteredEvents() {
  const filter = $('#filter').value;
  return events.filter(event => filter === 'all' || event.kind === filter);
}

function showLog() {
  const panel = $('#log');
  panel.replaceChildren();
  for (const { time, kind, text } of filteredEvents()) {
    const row = document.createElement('div');
    row.className = kind;
    for (const value of [time, kinds[kind], text]) {
      const field = document.createElement('span');
      field.textContent = value;
      row.append(field);
    }
    panel.append(row);
  }
  if (!panel.children.length) panel.textContent = 'Нет событий';
  panel.scrollTop = panel.scrollHeight;
  $('#save').disabled = !filteredEvents().length;
  $('#clear').disabled = !events.length;
}

$('#filter').onchange = showLog;
on('#clear', () => { events.length = 0; showLog(); });
on('#save', () => {
  const rows = filteredEvents().map(({ time, kind, text }) => `${time} [${kinds[kind]}] ${text}`);
  const a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([rows.join('\n')], { type: 'text/plain' }));
  a.download = 'rusty32.log';
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
});

function notify(text, offline = false) {
  $('#notice').hidden = !text;
  $('#notice-text').textContent = text;
  $('#retry').hidden = $('#test').hidden = !offline;
  $('#dismiss').hidden = offline;
}

function report(error) {
  notify(error.message, !session);
  log('error', error.message);
}

// Queue a user action behind any in-flight instruction. Never overlap IPC
// calls or execute queued actions against a reconnected emulator.
function act(action, { tick = false, queuePin = false, onError = report } = {}) {
  if (!session || loading || (busy && !queuePin)) return;
  // Serialize GPIO presses without dropping the next click while waiting for IPC.
  const exclusive = !tick && !queuePin;
  const owner = session;
  clearTimeout(timer);
  if (exclusive) busy = true;
  pending = pending.then(async () => {
    try {
      if (session === owner && (!tick || session.running)) await action();
    } catch (error) {
      if (error instanceof IpcError) {
        session = null;
        $('#edit').close();
        report(error);
      } else {
        onError(error);
      }
    } finally {
      if (exclusive) busy = false;
      render();
      if (!busy) schedule();
    }
  });
  return pending;
}

function logProgram() {
  const { program, startAddress } = session;
  log('system', `Загружена ${program.name} · ${program.bytes.length} Б · ROM ${hex(startAddress)}`);
  if (program === demo) log('cpu', 'Регистры инициализированы · R1 = 10, R2 = 20, R5 = 0x3FFB0000');
  if (program === counter) log('cpu', 'Циклический счётчик · следите за R2');
}

async function openSession(test = false) {
  if (loading || busy) return;
  loading = true;
  clearTimeout(timer);
  await pending;
  clearTimeout(timer);
  if (session?.running && desktop && !testing) {
    try { await session.pause(); } catch (error) { log('error', error.message); }
  }
  session = null;
  testing = test;
  notify('');
  toggleMenu(false);
  $('#add-point .error').hidden = true;
  render();
  try {
    const source = embedded && url === defaultUrl ? 'data:application/wasm;base64,' + embedded : url;
    if (desktop && !test && !isTauri()) throw new Error('Откройте интерфейс в приложении Tauri.');
    const core = test ? createFixture() : desktop ? tauriCore() : await connect(source);
    session = await Session.create(core, desktop && !test ? null : demo);
    log('system', test ? 'Тестовый режим · данные demo.bin'
      : desktop ? 'Ядро подключено через Tauri · выберите программу' : 'Ядро Rusty32 подключено · WebAssembly');
    if (session.program) logProgram();
    if (core.canRun === false) log('system', 'run_for не подключён. Доступен ручной шаг.');
  } catch (error) {
    report(error);
  } finally {
    loading = false;
    render();
  }
}

function schedule() {
  clearTimeout(timer);
  if (session?.running && !busy && !loading && session.state !== 'fault') {
    timer = setTimeout(() => act(() => advance(false), { tick: true }), 1000 / Number($('#speed').value));
  }
}

async function advance(step) {
  await session.advance();
  if (step) log('cpu', `Шаг · PC ${hex(session.cpu.pc)} · такты ${session.cpu.cycles}`);
  if (session.state === 'finished') {
    log('cpu', `Программа завершена · PC ${hex(session.cpu.pc)} · такты ${session.cpu.cycles}`);
  }
  if (session.state === 'breakpoint') log('cpu', `Остановка на ${hex(session.cpu.pc)}`);
}

on('#start', () => act(async () => {
  if (session.state === 'finished') await session.reset();
  await session.start();
  log('cpu', session.state === 'breakpoint' ? `Остановка на ${hex(session.cpu.pc)}` : 'Выполнение запущено');
  // Execute immediately so a pause before the timer cannot leave a pending
  // skip_once at a breakpoint in the Rust debugger.
  if (session.running) await advance(false);
}));
on('#pause', () => act(async () => {
  await session.pause();
  log('cpu', `Пауза · PC ${hex(session.cpu.pc)}`);
}));
on('#step', () => act(() => advance(true)));
on('#reset', () => act(async () => {
  clearTimeout(timer);
  notify('');
  await session.reset();
  log('cpu', 'Сброс CPU и GPIO · программа подготовлена к запуску');
}));
$('#speed').onchange = schedule;

function choose(program) {
  return act(async () => {
    loading = true;
    render();
    try {
      await session.load(program);
    } finally {
      loading = false;
    }
    $('#add-point .error').hidden = true;
    notify('');
    logProgram();
  });
}

on('#demo', () => choose(demo));
on('#counter', () => choose(counter));
on('#upload', () => $('#file').click());
$('#file').onchange = async event => {
  const file = event.target.files[0];
  event.target.value = '';
  if (!file || !session || session.running || testing) return;
  loading = true;
  render();
  try {
    checkSize(file.size);
    const bytes = new Uint8Array(await file.arrayBuffer());
    if (bytes[0] === 0xe9 || (bytes[0] === 0x7f && bytes[1] === 69 && bytes[2] === 76 && bytes[3] === 70)) {
      throw new Error('Нужен сырой код Rusty32. Образы ESP-IDF и ELF не поддерживаются.');
    }
    loading = false;
    await choose({ name: file.name, bytes });
  } catch (error) {
    report(error);
  } finally {
    loading = false;
    render();
  }
};

function toggleMenu(show) {
  $('#examples').hidden = !show;
  $('#browse').setAttribute('aria-expanded', show);
}
document.addEventListener('click', event => {
  toggleMenu(Boolean(event.target.closest('#browse')) && $('#examples').hidden);
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape') {
    toggleMenu(false);
    if (!document.querySelector('dialog[open]')) setExpanded(false);
  }
});

function setExpanded(expanded) {
  $('.device').classList.toggle('expanded', expanded);
  document.body.classList.toggle('zoom', expanded);
  const button = $('#expand');
  button.title = expanded ? 'Свернуть плату' : 'Развернуть плату';
  button.setAttribute('aria-label', button.title);
  button.innerHTML = expanded ? '<i data-lucide="minimize-2"></i>' : '<i data-lucide="maximize-2"></i>';
  drawIcons();
}
on('#expand', () => setExpanded(!$('.device').classList.contains('expanded')));

for (const tab of all('[data-tab]')) {
  tab.onclick = () => {
    for (const item of all('[data-tab]')) {
      item.setAttribute('aria-pressed', tab === item);
      $('#' + item.dataset.tab).hidden = tab !== item;
    }
  };
}

for (const dialog of all('dialog')) {
  dialog.insertAdjacentHTML('beforeend', '<button class="plain icon close" data-close title="Закрыть" aria-label="Закрыть"><i data-lucide="x"></i></button>');
  dialog.querySelectorAll('[data-close]').forEach(button => { button.onclick = () => dialog.close(); });
}
for (const button of all('[data-open]')) {
  button.onclick = () => {
    $('#url').value = url;
    $('#' + button.dataset.open).showModal();
  };
}

on('#retry', () => openSession());
on('#test', () => openSession(true));
on('#dismiss', () => notify(''));
on('#use-test', () => { $('#settings').close(); openSession(true); });
$('#settings form').onsubmit = event => {
  event.preventDefault();
  url = $('#url').value.trim() || defaultUrl;
  $('#settings').close();
  openSession();
};

function pinLabel(pin, state) {
  if (!state) return `GPIO ${pin} · —`;
  const mode = state.output ? 'Выход' : 'Вход';
  return `GPIO ${pin} · ${mode} · ${state.level ? '1 (HIGH)' : '0 (LOW)'}`;
}

function switchPin(pin) {
  act(async () => {
    await session.setPin(pin, !session.pins[pin].level);
    lastPin = pin;
    log('gpio', pinLabel(pin, session.pins[pin]));
  }, { queuePin: true });
}

for (let pin = 0; pin < 40; pin++) {
  for (const parent of [pin < 20 ? '.top' : '.bottom', '#pin-grid']) {
    const button = document.createElement('button');
    button.dataset.pin = pin;
    button.textContent = pin;
    if (parent === '#pin-grid') button.append(document.createElement('small'));
    button.onclick = () => switchPin(pin);
    $(parent).append(button);
  }
}

function showRegister(index) {
  act(async () => {
    editIndex = index;
    const value = await session.readRegister(index);
    $('#edit-title').textContent = `Регистр R${index}`;
    $('#word').value = decimal ? value : hex(value);
    $('#edit .error').hidden = true;
    $('#edit').showModal();
    $('#word').select();
  });
}

for (let index = 0; index < 16; index++) {
  const button = document.createElement('button');
  button.innerHTML = `<span>R${index}</span><b>—</b>`;
  button.onclick = () => showRegister(index);
  $('#values').append(button);
}

function handleForm(selector, action) {
  $(selector).onsubmit = event => {
    event.preventDefault();
    const message = $(selector + ' .error');
    message.hidden = true;
    act(action, { onError(error) {
      message.hidden = false;
      message.textContent = error.message;
    } });
  };
}

handleForm('#edit form', async () => {
  const value = parseWord($('#word').value);
  await session.writeRegister(editIndex, value);
  log('cpu', `R${editIndex} ← ${hex(value)}`);
  $('#edit').close();
});

on('#hex', () => { decimal = false; render(); });
on('#dec', () => { decimal = true; render(); });
on('#refresh', () => act(async () => {
  await session.refresh();
  log('cpu', `Снимок CPU · PC ${hex(session.cpu.pc)} · такты ${session.cpu.cycles}`);
}));

on('#current', () => { $('#address').value = hex(session.cpu.pc); });
handleForm('#add-point', async () => {
  const address = parseWord($('#address').value);
  if (address < session.startAddress || address >= session.endAddress) {
    throw new Error(`Адрес вне программы. Диапазон ${hex(session.startAddress)}–${hex(session.endAddress - 1)}.`);
  }
  if (session.points.includes(address)) throw new Error('Такая точка уже есть.');
  await session.breakpoint('add_breakpoint', address);
  $('#address').value = '';
  log('cpu', `Добавлена точка остановки · ${hex(address)}`);
});
on('#remove-all', () => act(async () => {
  await session.breakpoint('clear_breakpoints');
  log('cpu', 'Точки остановки удалены');
}));

function renderPoints() {
  const points = session?.points ?? [];
  $('#count').hidden = $('#remove-all').hidden = !points.length;
  $('#count').textContent = points.length;
  const list = $('#point-list');
  const key = points.join(',');
  if (list.dataset.key === key) return;
  list.dataset.key = key;
  list.replaceChildren();
  if (!points.length) list.textContent = 'Нет точек остановки';
  for (const address of points) {
    const button = document.createElement('button');
    button.className = 'plain';
    button.title = `Удалить точку ${hex(address)}`;
    button.textContent = hex(address) + '  ×';
    button.onclick = () => act(async () => {
      await session.breakpoint('remove_breakpoint', address);
      log('cpu', `Удалена точка остановки · ${hex(address)}`);
    });
    list.append(button);
  }
}

function render() {
  const unavailable = !session || loading;
  const disabled = unavailable || !session.program;
  const running = session?.running;
  const state = loading ? 'loading' : session?.state ?? 'offline';
  const link = loading ? 'loading' : !session ? 'offline' : testing ? 'test' : 'live';
  $('#connection').dataset.link = link;
  $('#connection span').textContent = {
    loading: 'Загрузка…', offline: 'Ядро недоступно', test: 'Тестовый режим', live: desktop ? 'Tauri подключён' : 'Ядро подключено',
  }[link];
  $('#state').dataset.state = state;
  $('#state span').textContent = labels[state];
  $('.board').dataset.state = state;
  $('#filename').textContent = session?.program?.name ?? 'Программа';
  $('#size').textContent = session?.program ? session.program.bytes.length + ' Б' : '';
  $('#browse').title = session?.program?.name ?? 'Выбрать пример';
  $('#upload').disabled = $('#counter').disabled = unavailable || running || testing;
  $('#browse').disabled = unavailable || running;
  $('#start').disabled = disabled || running || state === 'fault' || session.core.canRun === false;
  $('#start span').textContent = state === 'finished' ? 'Заново' : 'Запуск';
  $('#pause').disabled = !running;
  $('#step').disabled = disabled || running || state === 'finished' || state === 'fault';
  $('#reset').disabled = $('#refresh').disabled = disabled;
  for (const field of all('#add-point input, #add-point button, #remove-all')) field.disabled = disabled;
  for (const button of all('[data-open="settings"]')) button.disabled = loading;

  $('#pc').textContent = session?.cpu ? hex(session.cpu.pc) : '—';
  $('#cycles').textContent = session?.cpu?.cycles ?? '—';
  const pins = session?.pins ?? [];
  $('#high').textContent = pins.length ? `${pins.filter(p => p.level).length} / ${pins.length}` : '—';
  if (!pins[lastPin]?.output) lastPin = undefined;
  $('#pin-hint').textContent = lastPin === undefined ? pinHint : pinLabel(lastPin, pins[lastPin]);
  $('#hex').setAttribute('aria-pressed', !decimal);
  $('#dec').setAttribute('aria-pressed', decimal);
  all('#values button').forEach((button, index) => {
    const value = session?.cpu?.registers[index];
    button.disabled = disabled || running;
    button.querySelector('b').textContent = !session?.cpu ? '—' : decimal ? value : hex(value);
    button.classList.toggle('nonzero', Boolean(value));
    button.title = !session?.cpu ? '' : `R${index} · ${hex(value)} · ${value}${running ? '' : ' · Изменить'}`;
  });
  for (const button of all('[data-pin]')) {
    const pin = Number(button.dataset.pin);
    const state = pins[pin];
    button.disabled = disabled || !state;
    const title = pinLabel(pin, state);
    if (button.title === title) continue;
    button.title = title;
    button.setAttribute('aria-label', button.title);
    button.setAttribute('aria-pressed', Boolean(state?.level));
    const mode = state?.output ? 'output' : 'input';
    button.dataset.mode = state ? mode : 'unknown';
    const indicator = button.querySelector('small');
    if (indicator) {
      indicator.textContent = state ? `${state.output ? 'OUT' : 'IN'} ${Number(state.level)}` : '—';
    }
  }
  renderPoints();
}

$('#web-settings').hidden = desktop;
$('#native-info').hidden = !desktop;
$('#url').disabled = desktop;
drawIcons();
openSession();
