import { expect, test } from '@playwright/test';

test('WASM: real demo and debugger', async ({ page }) => {
  await page.goto('/');
  await expect(page.locator('#connection')).toHaveText('Ядро подключено');
  await page.click('#dec');
  await page.click('[data-tab="points"]');
  await page.fill('#address', '0x40000003');
  await page.click('#add-point .primary');
  await page.selectOption('#speed', '10');
  await page.click('#start');
  await expect(page.locator('#state')).toHaveText('Точка остановки');
  await expect(page.locator('#cycles')).toHaveText('1');
  await page.click('#step');
  await expect(page.locator('#pc')).toHaveText('0x40000006');
  await page.click('#start');
  await expect(page.locator('#state')).toHaveText('Завершено');
  await page.click('[data-tab="registers"]');
  await expect(page.locator('#values b').nth(4)).toHaveText('30');
  await page.click('.pins [data-pin="2"]');
  await expect(page.locator('#high')).toHaveText('1 / 40');
  await page.click('#reset');
  await expect(page.locator('#high')).toHaveText('0 / 40');
  await page.click('#values button:nth-child(2)');
  await page.fill('#word', '-1');
  await page.click('#edit .primary');
  await expect(page.locator('#edit .error')).toBeVisible();
  await page.fill('#word', '0x16');
  await page.click('#edit .primary');
  await page.click('#step');
  await expect(page.locator('#values b').nth(3)).toHaveText('42');
  await page.click('[data-tab="points"]');
  await page.click('#remove-all');
  await expect(page.locator('#point-list')).toHaveText('Нет точек остановки');
});

test('WASM: counter, pause, file upload and errors', async ({ page }) => {
  await page.goto('/');
  await page.click('#browse');
  await page.click('#counter');
  await page.selectOption('#speed', '10');
  await page.click('#start');
  await expect.poll(async () => Number(await page.textContent('#cycles'))).toBeGreaterThan(2);
  await expect(page.locator('#step')).toBeDisabled();
  await page.click('#pause');
  await expect(page.locator('#state')).toHaveText('Пауза');
  const before = Number(await page.textContent('#cycles'));
  await page.click('#step');
  await expect(page.locator('#cycles')).toHaveText(String(before + 1));
  const upload = bytes => page.setInputFiles('#file', {
    name: 'user.bin', mimeType: 'application/octet-stream', buffer: Buffer.from(bytes),
  });
  await upload([]);
  await expect(page.locator('#notice')).toContainText('Пустой');
  await expect(page.locator('#filename')).toHaveText('counter.bin');
  await upload([0x0e, 0, 0]);
  await page.click('#step');
  await expect(page.locator('#notice')).toContainText('IllegalInstruction');
  await expect(page.locator('#start')).toBeDisabled();
  await upload([0xf0, 0x20, 0]);
  await page.click('#start');
  await expect(page.locator('#state')).toHaveText('Завершено');
  await expect(page.locator('#pc')).toHaveText('0x40000003');
  await page.selectOption('#filter', 'error');
  await expect(page.locator('#log .error')).toHaveCount(2);
  const download = page.waitForEvent('download');
  await page.click('#save');
  expect((await download).suggestedFilename()).toBe('rusty32.log');
  await page.click('#clear');
  await expect(page.locator('#log')).toHaveText('Нет событий');
});

test('Disconnected WASM, explicit test mode and reconnection', async ({ page }) => {
  await page.route('**/*.wasm', route => route.abort());
  await page.goto('/');
  await expect(page.locator('#connection')).toHaveText('Ядро недоступно');
  await expect(page.locator('#start')).toBeDisabled();
  await page.click('#retry');
  await expect(page.locator('#test')).toBeVisible();
  await page.click('#test');
  await expect(page.locator('#connection')).toHaveText('Тестовый режим');
  await expect(page.locator('#upload')).toBeDisabled();
  await page.selectOption('#speed', '20');
  await page.click('#start');
  await expect(page.locator('#state')).toHaveText('Завершено');
  await expect(page.locator('#values b').nth(4)).toHaveText('0x0000001E');
  await page.unrouteAll();
  await page.click('#connection');
  await page.fill('#url', '/missing.wasm');
  await page.click('#settings .primary');
  await expect(page.locator('#connection')).toHaveText('Ядро недоступно');
  await page.click('#connection');
  await page.fill('#url', '/rusty32_web.wasm');
  await page.click('#settings .primary');
  await expect(page.locator('#connection')).toHaveText('Ядро подключено');
  await expect(page.locator('#cycles')).toHaveText('0');
});

test('Mobile: controls fit, GPIO follows the board, no overflow', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 780 });
  await page.goto('/');
  await page.click('[data-tab="gpio"]');
  await page.click('#pin-grid [data-pin="39"]');
  await expect(page.locator('.pins [data-pin="39"]')).toHaveAttribute('aria-pressed', 'true');
  await page.click('#expand');
  await page.click('.pins [data-pin="39"]');
  await page.keyboard.press('Escape');
  await expect(page.locator('#high')).toHaveText('0 / 40');
  expect(await page.evaluate(() => document.body.scrollWidth)).toBe(360);
});
test('Standalone GPIO shows the actual level under the cursor and resets to input', async ({ context, page }) => {
  await context.setOffline(true);
  await page.goto(new URL('../Rusty32.html', import.meta.url).href);
  await expect(page).toHaveTitle('Rusty32');
  await expect(page.locator('#connection')).toHaveText('Ядро подключено');
  await page.click('[data-tab="gpio"]');
  const pin = page.locator('.pins [data-pin="2"]');
  const status = page.locator('#pin-grid [data-pin="2"] small');
  const fill = () => pin.evaluate(el => getComputedStyle(el, '::after').backgroundColor);
  await expect(status).toHaveText('IN 0');
  await pin.hover();
  const low = await fill();
  await pin.click();
  await expect(status).toHaveText('OUT 1');
  await expect(pin).toHaveAttribute('aria-pressed', 'true');
  expect(await fill()).not.toBe(low);
  await pin.click();
  await expect(status).toHaveText('OUT 0');
  expect(await fill()).toBe(low);
  await expect(page.locator('#pin-hint')).toContainText('0 (LOW)');

  await page.click('#pin-grid [data-pin="39"]');
  await expect(page.locator('.pins [data-pin="39"]')).toHaveAttribute('aria-pressed', 'true');
  await page.click('.pins [data-pin="0"]');
  await expect(page.locator('#high')).toHaveText('2 / 40');
  await page.evaluate(() => {
    for (const pin of [0, 12, 12, 23]) {
      document.querySelector(`.pins [data-pin="${pin}"]`).click();
    }
  });
  await expect(page.locator('#pin-grid [data-pin="23"] small')).toHaveText('OUT 1');
  await expect(page.locator('#pin-grid [data-pin="12"] small')).toHaveText('OUT 0');
  await expect(page.locator('#high')).toHaveText('2 / 40');
  await page.click('#reset');
  await expect(page.locator('#pin-grid small', { hasText: 'IN 0' })).toHaveCount(40);
  await expect(page.locator('.pins [aria-pressed="true"]')).toHaveCount(0);
  await expect(page.locator('#high')).toHaveText('0 / 40');
});

test('Single HTML runs the Rust core with networking disabled', async ({ context, page }) => {
  await context.setOffline(true);
  await page.goto(new URL('../Rusty32.html', import.meta.url).href);
  await expect(page.locator('#connection')).toHaveText('Ядро подключено');
  await page.selectOption('#speed', '20');
  await page.click('#start');
  await expect(page.locator('#state')).toHaveText('Завершено');
  await expect(page.locator('#values b').nth(4)).toHaveText('0x0000001E');
  expect(await page.locator('.board img').evaluate(image => image.naturalWidth)).toBeGreaterThan(0);
});
