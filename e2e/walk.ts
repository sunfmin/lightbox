// What lightbox's flow scripts share: the reader's window, zone and clock,
// so a page reads the same each run, and a step's picture.
import { test, type Page } from '@playwright/test';

// A day past the fixture store's first batch, as pictures/pictures.py has it.
const NOW = (1793610000 + 86400) * 1000;

export const reader = { viewport: { width: 1440, height: 900 }, locale: 'en-GB', timezoneId: 'UTC' };

export const open = async (page: Page, path: string) => {
  await page.clock.setFixedTime(NOW);
  await page.goto(path);
};

/** The page as it is, attached as `step`, `[step:<name>]`: its pictures in view loaded. */
export const picture = async (page: Page, step: string) => {
  await page.waitForLoadState('networkidle');
  await test.info().attach(step, { body: await page.screenshot(), contentType: 'image/png' });
};
