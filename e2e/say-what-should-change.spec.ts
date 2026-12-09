import { expect, test, type Page } from '@playwright/test';
import { at, comment, desk, listed, loaded, named, open, panel, person, picture, reader, receipt } from './walk';

test.use(reader);
// The tests share one store, so what reads the comments it began with is first.
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(120_000);

const said = (page: Page) => page.locator('.about .remark');

test("[finding:read-what-was-said] an earlier comment is read beside the picture with its state and the agent's note, its place marked on its own version; a picture with neither says nothing", async ({ page }) => {
  await open(page, `${at('harbor')}&card=flow%3ACheck+today%27s+tide&step=2`);
  await expect(said(page)).toHaveCount(2);
  await expect(said(page).first()).toContainText('Too much space under the next tide');
  await expect(said(page).first()).toContainText('Unread on v2');
  const acted = said(page).last();
  await expect(acted).toContainText('The harbour name is clipped');
  await expect(acted).toContainText('Done on v2');
  await expect(acted.getByText("Shortened to the harbour's own name")).toBeVisible();
  await expect(page.locator('.view .mark')).toHaveCount(0);
  await page.keyboard.press('b');
  await expect(page.locator('.view figure').first().locator('.mark')).toHaveText(['2', '1']);
  await expect(page.locator('.view figure').last().locator('.mark')).toHaveCount(0);
  const read = page.waitForResponse(/\/past$/);
  await page.keyboard.press('ArrowLeft');
  await read;
  await expect(page.locator('.about h2')).toHaveText('Open');
  await expect(page.locator('.about h3')).toHaveText(['Also drawn in']);
});

test('[finding:acted-then-looked] a comment acted on leads the list, and once its picture is looked at again it no longer does', async ({ page }) => {
  const looks = await person(page);
  await page.goto(at('pilot'));
  await expect(page.locator('.list .group h2').first()).toHaveText(/Your comments, acted on\s*1/);
  await expect(named(page)).toHaveText('Share a chart');
  await expect(page.locator('.work .level .mark-said')).toHaveText(/acted on/);
  await expect(said(page)).toContainText('It names the mate it was sent to');
  await loaded(page);
  await picture(page, '[step:Find it acted on]');
  await page.clock.runFor(2000);
  await expect.poll(() => looks.length).toBe(1);
  await page.reload();
  await expect(page.locator('.list .group h2').first()).not.toHaveText(/acted on/);
  await listed(page, 'Share a chart').click();
  await page.locator('.work .run button', { hasText: 'Chart sent' }).click();
  await expect(page.locator('.work .level .mark-said')).toHaveCount(0);
  await loaded(page);
  await picture(page, '[step:Look again]');
});

const HARBOR = 'Name the harbour in full';
const LANTERN = 'Say which log this is';
const BEACON = 'Say how far the light reaches';

/** A comment on the harbor project's changed step, then one on the lantern project's log, the first pictured. */
const both = async (page: Page) => {
  await desk(page, 'harbor');
  await listed(page, "Check today's tide").click();
  await page.locator('.work .run button', { hasText: 'Signed in' }).click();
  await comment(page, HARBOR);
  await picture(page, '[step:Comment on a picture]');
  await desk(page, 'lantern');
  await comment(page, LANTERN);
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
  await panel(page).locator('.record', { hasText: HARBOR }).waitFor();
  expect(Math.abs((await down()) - before)).toBeLessThan(2);
});

test('[finding:comments-gathered] comments on two projects are kept, and one send files a needs-change review of each batch', async ({ page }) => {
  await desk(page, 'harbor');
  await expect(panel(page)).toBeHidden();
  await both(page);
  await page.reload();
  await expect(panel(page).locator('.record')).toHaveText([new RegExp(HARBOR), new RegExp(LANTERN)]);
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
  await panel(page).getByRole('button', { name: /^Send/ }).click();
  await expect(receipt(page).locator('article.receipt')).toHaveCount(2);
  await expect(receipt(page).getByRole('heading', { name: /^harbor#\d+ Act on lightbox review/ })).toBeVisible();
  await picture(page, '[step:Send it all]');
  const sent = await Promise.all(reviews.map(async (review) => (await page.request.get(`/api/reviews/${review}`)).json()));
  expect(sent.map((one) => one.batch).sort()).toEqual(batches.sort());
  expect(sent.flatMap((one) => one.images.map((image: { verdict: string }) => image.verdict))).toEqual(['needs_change', 'needs_change']);
  await page.keyboard.press('Escape');
  await expect(panel(page)).toBeHidden();
});

test('[finding:failed-send-stays] a send that fails for one project keeps its comments, with why, and the other is sent', async ({ page }) => {
  // Cards of their own: the test before sent what it wrote on its cards.
  await desk(page, 'harbor');
  await listed(page, 'Set an alert').click();
  await comment(page, HARBOR);
  await desk(page, 'beacon');
  await comment(page, BEACON);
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
  await panel(page).getByRole('button', { name: /^Send/ }).click();
  await expect(receipt(page).locator('article.unsent')).toContainText('the store is locked');
  await page.keyboard.press('Escape');
  await expect(panel(page)).toContainText(HARBOR);
  await expect(panel(page)).toContainText('the store is locked');
  await expect(panel(page)).not.toContainText(BEACON);
});

/** A comment left unsent on a step of the harbor project's. */
const leave = async (page: Page, text: string) => {
  await open(page, `${at('harbor')}&card=flow%3ACheck+today%27s+tide&step=2`);
  await comment(page, text);
};
/** The harbor project's draft in the review column. */
const unsent = (page: Page) => panel(page).locator('section.drafted', { hasText: 'harbor' });

test('[finding:draft-found-again] the first page gathers what is not sent, and leads to where it is', async ({ page }) => {
  await leave(page, 'Name the harbour in full');
  await desk(page, 'lantern');
  await unsent(page).waitFor();
  await expect(unsent(page)).toContainText('Name the harbour in full');
  await unsent(page).locator('.record .go').first().click();
  // Of another project: in the batch that drew it.
  await expect(page).toHaveURL(/\?batch=5&image=/);
  await expect(page.locator('.work .about h2')).toHaveText('Signed in');
  await expect(page.locator('.work .mark.drafted')).toHaveCount(1);
});

test('[finding:draft-sent-once] sent from the desk, the draft is no longer counted', async ({ page }) => {
  await leave(page, 'Say which tide is next');
  await page.goto(at('harbor'));
  await panel(page).getByRole('button', { name: /^Send/ }).click();
  await expect(receipt(page)).toContainText('Say which tide is next');
  await page.goto(at('harbor'));
  await page.locator('.work .head h1').waitFor();
  await expect(unsent(page)).toHaveCount(0);
});

test('[finding:fold-keeps-the-count] the review folded still shows how much is not sent', async ({ page }) => {
  await leave(page, 'Larger times');
  await panel(page).getByRole('button', { name: 'Fold the review' }).click();
  await panel(page).locator('.record').waitFor({ state: 'hidden' });
  await expect(panel(page).locator('button.unsent')).toContainText('1');
});

test('[finding:sheet-opens] on a phone, the bar at the foot opens the review', async ({ page }) => {
  await leave(page, 'Larger times');
  await page.setViewportSize({ width: 390, height: 844 });
  await panel(page).locator('.record').waitFor({ state: 'hidden' });
  await panel(page).locator('button.unsent').click();
  await expect(panel(page).locator('.record')).toBeVisible();
});

test('[finding:one-issue-for-two-batches] comments on two batches, sent together, are in one issue', async ({ page }) => {
  for (const batch of [1, 2]) {
    await open(page, `/?batch=${batch}&card=flow%3ACheck+today%27s+tide&step=2`);
    await comment(page, `Seen in batch ${batch}`);
  }
  await panel(page).getByRole('button', { name: 'Send 2 comments' }).click();
  const went = receipt(page).locator('article.receipt h3 .issue');
  await expect(went).toHaveText([/^harbor#\d+$/, /^harbor#\d+$/]);
  expect(new Set(await went.allInnerTexts()).size).toBe(1);
});

/** The ledger project's review, which reached no issue when it was sent. */
const undelivered = (page: Page) => page.locator('.list #reviews li');

test('[finding:receipt-says-why] its receipt says no agent has it, and why', async ({ page }) => {
  await desk(page, 'ledger');
  await undelivered(page).getByRole('button', { name: 'What you submitted' }).click();
  await expect(receipt(page)).toContainText('No agent has this review yet.');
  await expect(receipt(page)).toContainText('has the origin example.test/fixtures/ledger');
});

test('[finding:deliver-from-the-desk] a review not delivered says why on the desk, and delivered again from there says which issue it is', async ({ page }) => {
  await desk(page, 'ledger');
  await expect(undelivered(page)).toContainText('no checkout of `factorium checkout list` has the origin');
  await undelivered(page).getByRole('button', { name: 'Deliver again' }).click();
  await expect(receipt(page)).toContainText('Filed as a new issue');
  await expect(undelivered(page)).toHaveCount(0);
});
