import { expect, test, type Page } from '@playwright/test';
import { at, desk, open, picture, reader } from './walk';

test.use(reader);
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(90_000);

const named = (page: Page) => page.locator('.work .head h1');
const listed = (page: Page, name: string) => page.locator('a.listed', { hasText: name });
const deleted = (page: Page) => page.locator('.list details.gone');

test('[finding:deleted-in-the-list] what no test draws any more is folded at the foot of the list with its count, read once unfolded, and opens in the picture\'s place, saying when it went', async ({ page }) => {
  const asked: string[] = [];
  page.on('request', (request) => request.url().endsWith('/deleted') && asked.push(request.url()));
  await desk(page, 'beacon');
  await expect(deleted(page).locator('summary')).toHaveText(/Deleted\s*2 flows, 7 pictures/);
  expect(asked).toEqual([]);
  await deleted(page).locator('summary').click();
  await expect(deleted(page).locator('a.listed')).toHaveCount(9);
  await expect(deleted(page).locator('a.listed .told img')).toHaveCount(9);
  await listed(page, 'listing-2.png').click();
  await expect(named(page)).toHaveText('listing-2.png');
  const drawn = page.locator('.work .view img, .list details.gone a[aria-current] img');
  await expect.poll(() => drawn.evaluateAll((all) => all.map((one) => (one as HTMLImageElement).naturalWidth > 0))).toEqual([true, true]);
  await picture(page, '[step:Look at what was deleted]');
  await expect(page.locator('.work .about')).toContainText('No test draws it any more');
  await expect(page.locator('.work .about')).toContainText(/Last drawn .* by batch #8.*Dropped .* by batch #9/s);
  await expect(page.locator('.work .annotate, .work .about .level, .work .run .dot')).toHaveCount(0);
  await page.reload();
  await expect(named(page)).toHaveText('listing-2.png');
  expect(asked).toHaveLength(2);
});

test('[finding:deleted-flows] a flow that went, whole or in part, is walked as it was', async ({ page }) => {
  await desk(page, 'beacon');
  await deleted(page).locator('summary').click();
  await listed(page, 'Join').click();
  await expect(page.locator('.work .head')).toContainText('The flow is deleted');
  await expect(page.locator('.work .run button')).toHaveText([/1 Welcome/, /2 Signed in/]);
  await expect(page.locator('.work .about')).toContainText('No test draws it any more');
  await page.keyboard.press('ArrowRight');
  await expect(page.locator('.work .about h2')).toHaveText('Signed in');
  await expect(page.locator('.work .about')).toContainText('Drawn still, elsewhere');
  await deleted(page).locator('a.listed', { hasText: 'Find a light' }).click();
  await expect(page.locator('.work .head')).toContainText('the flow stays');
});

test('[finding:deleted-counts-nowhere] a project with nothing deleted and no text item has neither, and what is deleted leaves every count as it was', async ({ page }) => {
  await open(page, at('ledger'));
  await named(page).waitFor();
  await expect(deleted(page)).toHaveCount(0);
  await expect(page.locator('.list details.judged, .list a.listed[href*="card=texts"]')).toHaveCount(0);
  await desk(page, 'beacon');
  const counts = page.locator('.list .group:not(.gone) .counts, .list .group h2');
  const before = await counts.allTextContents();
  await deleted(page).locator('summary').click();
  await deleted(page).locator('a.listed').first().click();
  expect(await counts.allTextContents()).toEqual(before);
});

test('[finding:judged-text-read] the text items judged are folded under their row, each with its verdict and its note', async ({ page }) => {
  await desk(page, 'harbor');
  const judged = page.locator('.list details.judged');
  await expect(judged.locator('summary')).toHaveText(/Judged\s*1/);
  await expect(judged.locator('li')).toHaveCount(0);
  await judged.locator('summary').click();
  await expect(judged.locator('li')).toHaveText([/A tide is told by a bell.*Ignore.*A harbour is loud enough/s]);
  await picture(page, '[step:Read what was judged]');
});
