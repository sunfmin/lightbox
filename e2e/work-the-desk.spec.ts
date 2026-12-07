import { expect, test, type Page } from '@playwright/test';
import { open, picture, reader } from './walk';

test.use(reader);
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(90_000);

const named = (page: Page) => page.locator('.work .head h1');
const step = (page: Page) => page.locator('.work .about h2');
const listed = (page: Page, name: string) => page.locator('a.listed', { hasText: name });
const left = (page: Page) => page.locator('.list .left');

test('[finding:walk-by-keys] from the first page, by keys alone, a flow is walked, passed, and the pass undone', async ({ page }) => {
  await open(page, '/');
  await named(page).waitFor();
  await picture(page, '[step:Open lightbox]');
  await page.keyboard.press('j');
  await expect(named(page)).toHaveText("Check today's tide");
  await page.keyboard.press('ArrowRight');
  await expect(step(page)).toHaveText('Signed in');
  await expect(page.locator('.work .view figcaption')).toHaveText([/^Baseline, v2/, /^This version, v3/]);
  await picture(page, '[step:Walk to a changed step]');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowDown');
  await expect(step(page)).toHaveText('Empty');
  await picture(page, "[step:Look at a step's other state]");
  await page.keyboard.press('p');
  await expect(named(page)).toHaveText('Set an alert');
  await expect(listed(page, "Check today's tide")).toHaveClass(/passed/);
  await expect(left(page)).toHaveText('8 cards left');
  await picture(page, '[step:Pass the flow]');
  await page.keyboard.press('Enter');
  await expect(named(page)).toHaveText("Check today's tide");
  await expect(listed(page, "Check today's tide")).not.toHaveClass(/passed/);
  await expect(left(page)).toHaveText('9 cards left');
});

test("[finding:place-kept] a picture's address keeps its place on reload and Back", async ({ page }) => {
  await open(page, '/');
  await named(page).waitFor();
  await page.keyboard.press('j');
  await page.keyboard.press('ArrowRight');
  await expect(page).toHaveURL(/step=2/);
  await page.reload();
  await expect(step(page)).toHaveText('Signed in');
  await page.goBack();
  await expect(step(page)).toHaveText('Open');
});
