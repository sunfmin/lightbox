import { expect, test, type Page } from '@playwright/test';
import { at, desk, open, picture, reader, receipt } from './walk';

test.use(reader);
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(120_000);

const HARBOR = 'Name the harbour in full';
const LANTERN = 'Say which log this is';
const BEACON = 'Say how far the light reaches';

const column = (page: Page) => page.getByRole('complementary', { name: 'Your review' });
const listed = (page: Page, name: string) => page.locator('a.listed', { hasText: name });

/** A point of the desk's picture commented on, and gathered in the column. */
const note = async (page: Page, text: string) => {
  await page.locator('.work .annotate img').click({ position: { x: 120, y: 80 } });
  await page.getByPlaceholder('A comment on this point').fill(text);
  await page.getByRole('button', { name: 'Save' }).click();
  await column(page).locator('.record', { hasText: text }).waitFor();
};

/** A comment on the harbor project's changed step, then one on the lantern project's log, the first pictured. */
const both = async (page: Page) => {
  await desk(page, 'harbor');
  await listed(page, "Check today's tide").click();
  await page.locator('.work .run button', { hasText: 'Signed in' }).click();
  await note(page, HARBOR);
  await picture(page, '[step:Comment on a picture]');
  await desk(page, 'lantern');
  await note(page, LANTERN);
};

test('[finding:scroll-kept] the first comment, low on a tall picture, leaves it scrolled where it was', async ({ page }) => {
  // Before the tests that send: a picture no wider than the room the column leaves.
  await open(page, `${at('harbor')}&card=flow%3ACheck+today%27s+tide&step=1`);
  await page.locator('.work .annotate img').click({ position: { x: 120, y: 840 } });
  await page.getByPlaceholder('A comment on this point').fill(HARBOR);
  const down = () => page.locator('.work .stage').evaluate((stage) => stage.scrollTop);
  const before = await down();
  expect(before).toBeGreaterThan(50);
  await page.getByRole('button', { name: 'Save' }).click();
  await column(page).locator('.record', { hasText: HARBOR }).waitFor();
  expect(Math.abs((await down()) - before)).toBeLessThan(2);
});

test('[finding:comments-gathered] comments on two projects are kept, and one send files a needs-change review of each batch', async ({ page }) => {
  await desk(page, 'harbor');
  await expect(column(page)).toBeHidden();
  await both(page);
  await page.reload();
  await expect(column(page).locator('.record')).toHaveText([new RegExp(HARBOR), new RegExp(LANTERN)]);
  await picture(page, '[step:Comment on another project]');
  await expect(listed(page, 'Read the log')).toContainText('1 comment not sent');
  // The batch each commented picture was drawn in, as the drafts hold them.
  const batches: number[] = await page.evaluate(() =>
    Object.keys(localStorage)
      .filter((key) => key.startsWith('lightbox-draft-'))
      .flatMap((key) => Object.values(JSON.parse(localStorage.getItem(key) ?? '{}').images).map((one: any) => one.batch)),
  );
  const reviews: number[] = [];
  page.on('response', async (response) => {
    if (response.url().endsWith('/api/submit')) reviews.push((await response.json()).review);
  });
  await column(page).getByRole('button', { name: /^Send/ }).click();
  await expect(receipt(page).locator('article.receipt')).toHaveCount(2);
  await expect(receipt(page).getByRole('heading', { name: /^harbor#\d+ Act on lightbox review/ })).toBeVisible();
  await picture(page, '[step:Send it all]');
  const sent = await Promise.all(reviews.map(async (review) => (await page.request.get(`/api/reviews/${review}`)).json()));
  expect(sent.map((one) => one.batch).sort()).toEqual(batches.sort());
  expect(sent.flatMap((one) => one.images.map((image: { verdict: string }) => image.verdict))).toEqual(['needs_change', 'needs_change']);
  await page.keyboard.press('Escape');
  await expect(column(page)).toBeHidden();
});

test('[finding:failed-send-stays] a send that fails for one project keeps its comments, with why, and the other is sent', async ({ page }) => {
  // Cards of their own: the test before sent what it wrote on its cards.
  await desk(page, 'harbor');
  await listed(page, 'Set an alert').click();
  await note(page, HARBOR);
  await desk(page, 'beacon');
  await note(page, BEACON);
  // The harbor project's pictures, as its draft holds them.
  const harbor: number[] = await page.evaluate(() => {
    for (const key of Object.keys(localStorage).filter((key) => key.startsWith('lightbox-draft-'))) {
      const draft = JSON.parse(localStorage.getItem(key) ?? '{}');
      if (String(draft.name).includes('harbor')) return Object.values(draft.images).map((one: any) => one.image);
    }
    return [];
  });
  await page.route('**/api/submit', (route) => {
    const { review } = route.request().postDataJSON();
    if (!review.images.some((one: { image: number }) => harbor.includes(one.image))) return route.continue();
    return route.fulfill({ status: 500, contentType: 'application/json', body: '{"error": "the store is locked"}' });
  });
  await column(page).getByRole('button', { name: /^Send/ }).click();
  await expect(receipt(page).locator('article.unsent')).toContainText('the store is locked');
  await page.keyboard.press('Escape');
  await expect(column(page)).toContainText(HARBOR);
  await expect(column(page)).toContainText('the store is locked');
  await expect(column(page)).not.toContainText(BEACON);
});
