// What lightbox's flow scripts share: the reader's window, zone and clock,
// so a page reads the same each run, a step's picture, and the review beside
// a page.
import { test, type Page } from '@playwright/test';

// A day past the fixture store's first batch, as pictures/pictures.py has it.
const NOW = (1793610000 + 86400) * 1000;

export const reader = { viewport: { width: 1440, height: 900 }, locale: 'en-GB', timezoneId: 'UTC' };

export const open = async (page: Page, path: string) => {
  await page.clock.setFixedTime(NOW);
  await page.goto(path);
};

// The fixture store's projects, by name: each one's id, in the order they were added.
const PROJECTS = { harbor: 1, ledger: 2, compass: 3, beacon: 4, lantern: 5, almanac: 6 };

/** The desk at the project `name`. */
export const desk = async (page: Page, name: keyof typeof PROJECTS) => {
  await open(page, `/?project=${PROJECTS[name]}`);
  await page.locator('.work .head h1').waitFor();
};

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
