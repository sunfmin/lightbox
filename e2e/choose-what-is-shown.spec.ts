import { expect, test, type Page } from '@playwright/test';
import { open, picture, reader } from './walk';

test.use(reader);
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(90_000);

const step = (page: Page) => page.locator('.work .about h2');
const path = (page: Page) => page.locator('.work .about .path');
const choose = async (page: Page, name: string) => {
  await page.getByRole('button', { name, exact: true }).click();
  await page.getByRole('button', { name, exact: true, pressed: true }).waitFor();
  await path(page).waitFor();
};
/** The log's card, at its step `name`. */
const log = async (page: Page, name: string) => {
  await open(page, '/');
  await page.locator('a.listed', { hasText: 'Read the log' }).click();
  await page.locator('.work .run button', { hasText: name }).click();
  await path(page).waitFor();
};

// The choice is the store's, so each test begins and ends as before any.
test.afterEach(async ({ request }) => {
  await request.post('/api/display', { data: { command: 'display', width: 'wide', appearance: 'light' } });
});

test('[finding:switch-keeps-place] wide and light first; switched to Narrow, then Dark, the same step and state in each, and no list of the combinations', async ({ page }) => {
  await log(page, 'Archive');
  await expect(path(page)).toHaveText('render/wide-light/archive-years.png');
  await picture(page, '[step:See it wide and light]');
  await choose(page, 'Narrow');
  await expect(step(page)).toHaveText('Archive');
  await expect(path(page)).toHaveText('render/narrow-light/archive-years.png');
  await picture(page, '[step:Switch to narrow]');
  await choose(page, 'Dark');
  await expect(step(page)).toHaveText('Archive');
  await expect(path(page)).toHaveText('render/narrow-dark/archive-years.png');
  await expect(page.locator('.work .about')).not.toContainText('Also drawn in');
  await picture(page, '[step:Switch to dark]');
});

test('[finding:switch-remembered] what is chosen is kept on reload, and in another browser', async ({ page, browser, baseURL }) => {
  await log(page, 'Front page');
  await choose(page, 'Narrow');
  await page.reload();
  await expect(path(page)).toHaveText('render/narrow-light/front-latest.png');
  const other = await browser.newContext({ ...reader, baseURL });
  const second = await other.newPage();
  await log(second, 'Front page');
  await expect(path(second)).toHaveText('render/narrow-light/front-latest.png');
  await other.close();
});

test('[finding:only-in-dark] a state drawn only in the dark shows with light chosen, and says so', async ({ page }) => {
  await log(page, 'Entry');
  await page.keyboard.press('ArrowDown');
  await expect(path(page)).toHaveText('render/wide-dark/entry-night.png');
  await expect(page.locator('.work .about')).toContainText('Only in dark');
  await picture(page, '[step:A state only in dark]');
  await choose(page, 'Dark');
  await expect(step(page)).toHaveText('Night');
  await expect(page.locator('.work .about')).not.toContainText('Only in');
});

test('[finding:pass-only-shown] a flow passed wide and light stays open where it was, with nothing waiting, and waits again once narrow is chosen', async ({ page }) => {
  await log(page, 'Archive');
  const address = page.url();
  await page.keyboard.press('p');
  await page.locator('.said button').waitFor();
  await page.goto(address);
  await expect(page.locator('.work .head')).toContainText('Nothing waits here');
  await choose(page, 'Narrow');
  await expect(step(page)).toHaveText('Archive');
  await expect(page.getByRole('button', { name: 'Pass this flow' })).toBeVisible();
  await choose(page, 'Wide');
  await expect(step(page)).toHaveText('Archive');
});
