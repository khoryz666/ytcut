import { test as base, expect } from '@playwright/test';
import { readFile } from 'node:fs/promises';

// Every test fails on a console error, an uncaught exception or a request
// that leaves the site.
const test = base.extend({
  page: async ({ page }, use) => {
    const problems = [];
    page.on('console', (m) => m.type() === 'error' && problems.push(`console: ${m.text()}`));
    page.on('pageerror', (e) => problems.push(`exception: ${e.message}`));
    page.on('request', (r) => {
      const url = new URL(r.url());
      if (!['127.0.0.1', 'localhost'].includes(url.hostname) && url.protocol !== 'data:') {
        problems.push(`third-party request: ${r.url()}`);
      }
    });
    await use(page);
    expect(problems).toEqual([]);
  },
});

const grid = '#screen_ratzilla_grid';

/** The terminal's text, one string per row, as the native tests write it. */
async function screen(page) {
  const rows = await page.locator(`${grid} pre`).allTextContents();
  return rows.map((r) => r.replaceAll(' ', ' ').trimEnd());
}

async function shows(page, text) {
  await expect.poll(async () => (await screen(page)).join('\n'), { timeout: 5000 }).toContain(text);
}

async function start(page, query = '') {
  await page.goto(query);
  await expect(page.locator(grid)).toBeVisible();
  await page.locator('#try').click();
  await expect(page.locator('#screen')).toBeFocused();
}

test('Try it gives the player the keyboard and x plays a song', async ({ page }) => {
  await start(page);
  await shows(page, '12 songs');
  await page.keyboard.press('x');
  await shows(page, 'space pause');
});

test('/ filters the list', async ({ page }) => {
  await start(page);
  await page.keyboard.press('/');
  await page.keyboard.type('ferry');
  await shows(page, 'Last Ferry Out');
  const text = (await screen(page)).join('\n');
  expect(text).not.toContain('Glasshouse');
});

test('a cut is saved as a new song in the list', async ({ page }) => {
  await start(page);
  await page.keyboard.press('c');
  for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Enter');
  await shows(page, '13 songs');
  await shows(page, 'Second Sleep (0.');
});

test('a pasted link is added as a sample song', async ({ page }) => {
  await start(page);
  await page.keyboard.press('a');
  await page.locator('#screen').evaluate((el) => {
    const data = new DataTransfer();
    data.setData('text/plain', 'https://www.youtube.com/watch?v=abcdefghijk');
    el.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true }));
  });
  await shows(page, 'Enter download');
  await page.keyboard.press('Enter');
  await expect(page.locator('#demo-live')).toContainText('Demo: no real download');
  await expect.poll(async () => (await screen(page)).join('\n'), { timeout: 10000 }).toContain('13 songs');
});

test('Esc gives the keyboard back to the page', async ({ page }) => {
  await start(page);
  await page.keyboard.press('Escape');
  await expect(page.locator('#screen')).not.toBeFocused();
  await expect(page.locator('#demo-note')).toContainText('The keyboard is back with the page');
  await page.keyboard.press('Tab');
  await expect(page.locator('#screen')).not.toBeFocused();
});

test('the buttons work without a keyboard', async ({ page, isMobile }) => {
  test.skip(!isMobile, 'the buttons show on touch screens');
  await page.goto('');
  const play = page.getByRole('button', { name: 'Play', exact: true });
  await play.tap();
  await shows(page, 'space pause');
  await play.tap();
  await shows(page, 'space play');
});

test('a phone can save a cut with its own keyboard', async ({ page, isMobile }) => {
  test.skip(!isMobile, 'the buttons show on touch screens');
  await page.goto('');
  await page.getByRole('button', { name: 'Cut', exact: true }).tap();
  await expect(page.locator('#type')).toBeFocused();
  for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Enter');
  await shows(page, '13 songs');
});

test('each way to install shows its own command', async ({ page }) => {
  await page.goto('');
  await expect(page.locator('.copy:visible')).toHaveText(/cargo install ytcut --locked/);
  await page.getByText('Nix', { exact: true }).click();
  await expect(page.locator('.copy:visible')).toHaveText(/nix profile install/);
});

test('the page fits its screen and leads to Pocket', async ({ page }) => {
  await page.goto('');
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await expect(page.getByRole('link', { name: 'Get Pocket' })).toHaveAttribute('href', 'https://khoryz666.github.io/pocket/');
});

test('the first screen is the native snapshot', async ({ page, isMobile }) => {
  test.skip(isMobile, 'one size is enough');
  await page.goto('?size=80x24');
  await expect(page.locator(grid)).toBeVisible();
  const snap = await readFile(
    new URL('../../src/ui/snapshots/ytcut__ui__tests__snapshot__demo_80x24.snap', import.meta.url),
    'utf8',
  );
  const body = snap.split('---\n').slice(2).join('---\n').trimEnd();
  expect((await screen(page)).join('\n').trimEnd()).toBe(body);
});

test('without JavaScript the page shows a picture of the player', async ({ browser }) => {
  const context = await browser.newContext({ javaScriptEnabled: false });
  const page = await context.newPage();
  await page.goto('http://127.0.0.1:4173/ytcut/');
  await expect(page.locator('#screen .picture')).toContainText('12 songs');
  await expect(page.locator('#install')).toContainText('cargo install ytcut --locked');
  await context.close();
});
