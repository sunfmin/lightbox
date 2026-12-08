// What lightbox's flow scripts share: the reader's window, zone and clock,
// so a page reads the same each run, a step's picture, and the review beside
// a page.
import { test, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

// A day past the fixture store's first batch, as pictures/pictures.py has it.
export const NOW = (1793610000 + 86400) * 1000;

export const reader = { viewport: { width: 1440, height: 900 }, locale: 'en-GB', timezoneId: 'UTC' };

export const open = async (page: Page, path: string) => {
  await page.clock.setFixedTime(NOW);
  await page.goto(path);
};

// The fixture store's projects, by name: each one's id, in the order they were added.
const PROJECTS = { harbor: 1, ledger: 2, compass: 3, beacon: 4, lantern: 5, almanac: 6, pilot: 7 };

/** The desk's address at the project `name`. */
export const at = (name: keyof typeof PROJECTS) => `/?project=${PROJECTS[name]}`;

/** The desk at the project `name`. */
export const desk = async (page: Page, name: keyof typeof PROJECTS) => {
  await open(page, at(name));
  await page.locator('.work .head h1').waitFor();
};

/**
 * `page` as a person's own browser, whose looks count (one driven by automation sends none), its time
 * stopped at `NOW` until the test moves it: `page.clock.runFor`. What each look sent was answered, in order.
 */
export const person = async (page: Page) => {
  await page.addInitScript(() => Object.defineProperty(Navigator.prototype, 'webdriver', { get: () => false }));
  await page.clock.install({ time: NOW - 1000 });
  await page.clock.pauseAt(NOW);
  const looks: { image: number; looks: number; version: number }[] = [];
  page.on('response', async (response) => {
    if (response.url().endsWith('/api/look')) looks.push(await response.json());
  });
  return looks;
};

/** The card open on the desk, by its name. */
export const named = (page: Page) => page.locator('.work .head h1');

/** The step open on it, by its name. */
export const step = (page: Page) => page.locator('.work .about h2');

/** The card's row in the list. */
export const listed = (page: Page, name: string) => page.locator('a.listed', { hasText: name });

/** The picture `selector` finds loaded: the one open large, which from here is looked at. */
export const loaded = (page: Page, selector = '.work .annotate img') =>
  page.waitForFunction((selector) => {
    const image = document.querySelector<HTMLImageElement>(selector);
    return image?.complete && image.naturalWidth > 0;
  }, selector);

/** The page as it is, attached as `step`, `[step:<name>]`: its pictures in view loaded. */
export const picture = async (page: Page, step: string) => {
  await page.waitForLoadState('networkidle');
  await test.info().attach(step, { body: await page.screenshot(), contentType: 'image/png' });
};

/** The review being written, beside the page: there once it holds anything. */
export const panel = (page: Page) => page.locator('aside#review');

/** What a submit answers, or a listed review opens: the receipt over the page. */
export const receipt = (page: Page) => page.getByRole('dialog', { name: 'What you submitted' });

/** A point of this version commented on, and kept in the review. */
export const comment = async (page: Page, text: string) => {
  await page.locator('.annotate img').click({ position: { x: 200, y: 60 } });
  await page.getByPlaceholder('A comment on this point').fill(text);
  await page.getByRole('button', { name: 'Save' }).click();
  await panel(page).locator('.record', { hasText: text }).waitFor();
};

/** The `lightbox` the server was built with. */
export const LIGHTBOX = resolve(__dirname, '../target/debug/lightbox');

/** A git repo of a project `name` of its own, on `branch`, for a command to run in: whoever makes it removes it. */
export const repository = (name: string, branch: string) => {
  const cwd = mkdtempSync(join(tmpdir(), `lightbox-${name}-`));
  // No Orca on its path: it opens no tab of the person's.
  const env = { PATH: '/usr/bin:/bin', HOME: cwd };
  const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=a', '-c', 'user.email=a@example.test', ...args], { cwd, env });
  git('init', '-q', '-b', branch);
  git('remote', 'add', 'origin', `https://example.test/fixtures/${name}`);
  git('commit', '-q', '--allow-empty', '-m', 'first');
  return { cwd, env };
};
