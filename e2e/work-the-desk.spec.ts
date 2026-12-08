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
  await expect(page.locator('.work .view figcaption')).toHaveText([/^This version, v3/]);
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

/** The compass project's card, at its picture `name`. */
const shot = async (page: Page, name: string) => {
  await open(page, '/');
  await listed(page, 'shots').click();
  await page.locator('.work .run button', { hasText: name }).click();
  await page.locator('.work .about .path', { hasText: name }).waitFor();
  await page.waitForLoadState('networkidle');
};
test('[finding:side-by-side-kept] a change shows this version only, until B or its button sets the baseline beside it; the browser keeps the choice', async ({ page }) => {
  const captions = page.locator('.work .view > figure figcaption');
  const mode = page.getByRole('button', { name: 'Side by side' });
  await shot(page, 'warnings');
  await expect(captions).toHaveText([/^This version, v2/]);
  await page.keyboard.press('b');
  await expect(captions).toHaveText([/^Baseline, v1/, /^This version, v2/]);
  await expect(mode).toHaveAttribute('aria-pressed', 'true');
  await picture(page, '[step:Set the baseline beside it]');
  await page.reload();
  await expect(captions).toHaveText([/^Baseline, v1/, /^This version, v2/]);
  await mode.click();
  await expect(captions).toHaveText([/^This version, v2/]);
  await page.reload();
  await expect(mode).toHaveAttribute('aria-pressed', 'false');
  await expect(captions).toHaveText([/^This version, v2/]);
});

/** The picture seen in this version's place: its blob, and where it lies. */
const lies = (page: Page) =>
  page.locator('.work .view figure:has(.annotate)').evaluate((figure) => {
    const seen = [...figure.querySelectorAll('img')].filter((img) => img.checkVisibility({ visibilityProperty: true }));
    return seen.map((img) => {
      const { x, y, width, height } = img.getBoundingClientRect();
      return { blob: img.src.match(/[0-9a-f]{64}/)?.[0], loaded: img.naturalWidth > 0, x, y, width, height };
    });
  });
/** What is seen in this version's place when let go, and while held. */
const both = async (page: Page) => {
  const blob = (await page.locator('.work .view img.was').getAttribute('src'))?.match(/[0-9a-f]{64}/)?.[0];
  const now = await lies(page);
  return { now, before: [{ ...now[0], blob }] };
};

test("[finding:hold-before] holding H or its button shows the baseline in this version's place, and letting go, or the window losing focus, brings this version back", async ({ page }) => {
  await shot(page, 'warnings');
  const { now, before } = await both(page);
  await page.keyboard.down('h');
  expect(await lies(page)).toEqual(before);
  await picture(page, '[step:Hold to see before]');
  await page.keyboard.up('h');
  expect(await lies(page)).toEqual(now);
  await page.keyboard.down('h');
  await page.evaluate(() => window.dispatchEvent(new Event('blur')));
  expect(await lies(page)).toEqual(now);
  await page.keyboard.up('h');
  await page.getByRole('button', { name: 'Hold to see before' }).hover();
  await page.mouse.down();
  expect(await lies(page)).toEqual(before);
  await page.mouse.move(700, 20);
  await page.mouse.up();
  expect(await lies(page)).toEqual(now);
});

test('[finding:hold-before-beside] with the baseline beside it, holding H still shows it in place', async ({ page }) => {
  await shot(page, 'warnings');
  await page.keyboard.press('b');
  const beside = page.locator('.work .view figure:not(:has(.annotate)) img').first();
  const blob = (await beside.getAttribute('src'))?.match(/[0-9a-f]{64}/)?.[0];
  await page.waitForLoadState('networkidle');
  const [now] = await lies(page);
  await page.keyboard.down('h');
  expect(await lies(page)).toEqual([{ ...now, blob }]);
});

test('[finding:close-up] a small change is enlarged, before over now; a new picture and a whole change are not', async ({ page }) => {
  const close = page.locator('.work .close');
  await shot(page, 'warnings');
  await expect(close.locator('figcaption')).toHaveText(['Close up, before', 'Close up, now']);
  // The picture's width in the close-up, against its width on the stage.
  const enlarged = async () => {
    const width = await close.locator('img').first().evaluate((img) => img.getBoundingClientRect().width);
    return width / (await lies(page))[0].width;
  };
  // Alone, the picture is nearly as wide as its own pixels, which the close-up never passes.
  expect(await enlarged()).toBeGreaterThan(1.25);
  await page.keyboard.press('b');
  expect(await enlarged()).toBeGreaterThan(2);
  await page.keyboard.press('b');
  await shot(page, 'welcome');
  await expect(close).toHaveCount(0);
  await shot(page, 'home');
  await expect(close).toHaveCount(0);
});

test('[finding:full-width] a picture taller than the window keeps its full width, and its area scrolls to its end', async ({ page }) => {
  await open(page, '/');
  await listed(page, "Check today's tide").click();
  const seen = page.locator('.work .annotate img');
  // A phone's screen, 402 points wide and 874 tall.
  expect((await seen.boundingBox())?.width).toBe(402);
  const stage = page.locator('.work .stage');
  await stage.hover();
  await page.mouse.wheel(0, 5000);
  const end = async () => {
    const [picture, area] = [await seen.boundingBox(), await stage.boundingBox()];
    return picture!.y + picture!.height - (area!.y + area!.height);
  };
  await expect.poll(end).toBeLessThanOrEqual(0);
});
