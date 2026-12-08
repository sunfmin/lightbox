import { expect, test, type Page } from '@playwright/test';
import { at, NOW, person, picture, reader } from './walk';

test.use(reader);
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(90_000);

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const step = (page: Page) => page.locator('.work .about h2');
/** The picture open large, loaded: from here it is looked at. */
const large = (page: Page) =>
  page.waitForFunction(() => {
    const image = document.querySelector<HTMLImageElement>('.work .annotate img');
    return image?.complete && image.naturalWidth > 0;
  });
/** Another step and back: the picture opened anew. */
const again = async (page: Page) => {
  await page.keyboard.press('ArrowRight');
  await large(page);
  await page.keyboard.press('ArrowLeft');
  await large(page);
};
/** Whether the page's window is in front, as a browser tells it. */
const front = (page: Page, is: boolean) =>
  page.evaluate((is) => {
    document.hasFocus = () => is;
    dispatchEvent(new Event(is ? 'focus' : 'blur'));
  }, is);

test('[finding:look-counted] a picture open 2 seconds is looked at once, 10 minutes later not again, 31 minutes later once more', async ({ page }) => {
  const looks = await person(page);
  await page.goto(at('lantern'));
  await large(page);
  await page.clock.runFor(2 * SECOND);
  await expect.poll(() => looks.map((one) => one.looks)).toEqual([1]);
  await picture(page, '[step:Look at a picture]');
  await page.clock.runFor(10 * MINUTE);
  await again(page);
  await page.clock.runFor(2 * SECOND);
  await expect.poll(() => looks.map((one) => one.looks)).toEqual([1, 1]);
  await page.clock.runFor(21 * MINUTE);
  await again(page);
  await page.clock.runFor(2 * SECOND);
  await expect.poll(() => looks.map((one) => one.looks)).toEqual([1, 1, 2]);
  expect(new Set(looks.map((one) => one.image)).size).toBe(1);
});

test('[finding:look-none] left sooner, behind another window, or only small in the list, a picture is not looked at', async ({ page }) => {
  const looks = await person(page);
  await page.goto(at('harbor'));
  await large(page);
  await page.clock.runFor(1.9 * SECOND);
  await page.keyboard.press('ArrowRight');
  await expect(step(page)).toHaveText('Signed in');
  await large(page);
  await page.clock.runFor(1.9 * SECOND);
  await front(page, false);
  await page.clock.runFor(MINUTE);
  // In front again, its 2 seconds begin anew.
  await front(page, true);
  await page.clock.runFor(1.9 * SECOND);
  await front(page, false);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.clock.runFor(SECOND);
  await page.locator('.work .back').click();
  await front(page, true);
  await expect(page.locator('a.listed').first()).toBeVisible();
  await page.clock.runFor(MINUTE);
  await page.waitForLoadState('networkidle');
  expect(looks).toEqual([]);
});

test('[finding:look-at-new-version] a new version seen within the 30 minutes is the one last looked at, though not counted', async ({ page, request }) => {
  const looks = await person(page);
  await page.goto(`${at('harbor')}&card=flow%3ACheck+today%27s+tide&step=2`);
  await large(page);
  const shown = await page.locator('.work .annotate').evaluate((frame: HTMLElement) => ({ ...frame.dataset }));
  const image = Number(shown.image);
  // Its version before, looked at 10 minutes ago.
  const before = { command: 'look', image, version: 2, at: NOW / 1000 - 600 };
  await request.post('/api/look', { data: before });
  await page.clock.runFor(2 * SECOND);
  await expect.poll(() => looks).toEqual([{ image, looks: 1, version: 3 }]);
});

test('[finding:look-not-sent] a look that cannot be sent disturbs nothing, and a browser driven by automation sends none', async ({ page, context }) => {
  const wrong: string[] = [];
  page.on('pageerror', (error) => wrong.push(error.message));
  await person(page);
  await page.route('**/api/look', (route) => route.abort());
  await page.goto(`${at('lantern')}&card=flow%3ARead+the+log&step=1`);
  await large(page);
  const failed = page.waitForEvent('requestfailed');
  await page.clock.runFor(2 * SECOND);
  await failed;
  await page.keyboard.press('ArrowRight');
  await expect(step(page)).toHaveText('Archive');
  const driven = await context.newPage();
  let sent = 0;
  driven.on('request', (request) => (sent += Number(request.url().endsWith('/api/look'))));
  await driven.clock.install({ time: NOW });
  await driven.goto(at('lantern'));
  await large(driven);
  await driven.clock.runFor(MINUTE);
  expect([wrong, sent]).toEqual([[], 0]);
});

test('[finding:changed-stays] a picture changed since the last look is compared with that version for as long as it is open, and once left is no longer marked', async ({ page, request }) => {
  const looks = await person(page);
  const address = `${at('compass')}&card=directory%3Ashots&step=2`;
  await page.goto(address);
  const image = Number(await page.locator('.work .annotate').getAttribute('data-image'));
  for (const day of [5, 4, 3]) await request.post('/api/look', { data: { command: 'look', image, version: 1, at: NOW / 1000 - day * 86400 } });
  await page.goto(address);
  await large(page);
  const level = page.locator('.work .level');
  const compared = page.locator('.work .place .was');
  const marked = async () => {
    await expect(level.locator('b')).toHaveText('Looked at');
    await expect(level.locator('.rests')).toHaveText('looked at 3 times');
    await expect(level.locator('.mark-said')).toContainText('Changed since you looked');
    await expect(page.locator('.work figcaption[data-was]')).toHaveAttribute('data-was', 'Baseline, v1');
    await expect(compared).toHaveCount(1);
  };
  await marked();
  await page.clock.runFor(2 * SECOND);
  await expect.poll(() => looks).toEqual([{ image, looks: 4, version: 2 }]);
  // Drawn again under them, it still is what they opened.
  await page.setViewportSize({ width: 1400, height: 900 });
  await page.clock.runFor(SECOND);
  await marked();
  await picture(page, '[step:A picture changed since you looked]');
  const aligned = async () => {
    await expect(level.locator('b')).toHaveText('Aligned');
    await expect(level.locator('.rests')).toHaveText('looked at 4 times');
    await expect(level.locator('.mark-said')).toHaveCount(0);
    await expect(page.locator('.run [aria-current] .dot')).toHaveAttribute('title', 'Aligned');
  };
  await again(page);
  await aligned();
  await expect(page.locator('a.listed[aria-current] .counts')).toContainText('1 aligned');
  await page.goto(address);
  await aligned();
});
