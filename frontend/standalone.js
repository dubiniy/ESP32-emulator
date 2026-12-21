// Package the production build as one file for offline use (including file://).
import { readFileSync, writeFileSync } from 'node:fs';
import { extname } from 'node:path';

const read = path => readFileSync('dist/' + path, 'utf8');
const types = { '.svg': 'image/svg+xml', '.woff': 'font/woff', '.woff2': 'font/woff2' };

function embed(path) {
  const mime = types[extname(path)];
  if (!mime) throw new Error(`Unexpected asset ${path}`);
  return `data:${mime};base64,${readFileSync('dist/' + path, 'base64')}`;
}

const licenses = ['lucide', '@fontsource-variable/inter', '@fontsource/jetbrains-mono']
  .map(name => readFileSync(`node_modules/${name}/LICENSE`, 'utf8'))
  .concat(readFileSync('node_modules/@tauri-apps/api/LICENSE-MIT', 'utf8')).join('\n');
const wasm = readFileSync('dist/rusty32_web.wasm', 'base64');
const html = read('index.html')
  .replace(/(src|href)="(\/[^"]+\.svg)"/g, (_, attr, url) => `${attr}="${embed(url)}"`)
  .replace(/<link rel="stylesheet" [^>]*href="([^"]+)"[^>]*>/, (_, href) => {
    const css = read(href).replace(/url\(["']?(\/assets\/[^"')]+)["']?\)/g,
      (_, path) => `url(${embed(path)})`);
    return `<style>${css}</style>`;
  })
  .replace(/<script type="module" [^>]*src="([^"]+)"[^>]*><\/script>/, (_, src) => {
    const js = read(src).replace(/<\/script/gi, '<\\/script');
    return `<script type="application/wasm" id="embedded-core">${wasm}</script>
    <script type="module">${js}</script>`;
  });

if (/(src|href)="\/|url\(["']?\/assets\//.test(html)) throw new Error('Unbundled assets in HTML');
writeFileSync('Rusty32.html', html + `\n<!--\n${licenses}\n-->\n`);
