import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync } from 'node:fs';

const target = 'wasm32-unknown-unknown';
const file = 'rusty32_web.wasm';
const result = spawnSync('cargo', [
  'build', '--locked', '--release', '--manifest-path', 'wasm/Cargo.toml',
  '--target', target, '--target-dir', 'wasm/target',
], { stdio: 'inherit' });

if (result.status === 0) {
  mkdirSync('public', { recursive: true });
  copyFileSync(`wasm/target/${target}/release/${file}`, `public/${file}`);
} else {
  console.warn('Не удалось собрать ядро. Проверьте Cargo и rustup target add wasm32-unknown-unknown.');
  if (!process.argv.includes('--optional')) process.exit(1);
  console.warn(existsSync(`public/${file}`)
    ? 'Будет использована последняя локальная сборка ядра.'
    : 'В интерфейсе можно выбрать тестовый режим или указать URL готового модуля.');
}
