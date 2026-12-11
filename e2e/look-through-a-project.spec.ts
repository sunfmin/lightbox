import { expect, test, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { rmSync } from 'node:fs';
import { join } from 'node:path';
import { at, desk, LIGHTBOX, listed, loaded, named, NOW, open, person, picture, reader, repository, step } from './walk';

// The tests share one store, so those whose looks it counts are last.
test.use(reader);
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(120_000);

// The switcher.

const which = (page: Page) => page.locator('.switcher .which');
const projects = (page: Page) => page.locator('#projects li:visible');
/** Opens the project `name` by keys alone. */
const turn = async (page: Page, name: string) => {
  await page.keyboard.press('g');
  await page.keyboard.type(name);
  await page.keyboard.press('Enter');
  await which(page).getByText(name, { exact: true }).waitFor();
  await named(page).waitFor();
};

test('[finding:switch-by-keys] by keys alone a project is found and opened, and turned back to it is at the step left, on reload and at / too', async ({ page }) => {
  await open(page, '/');
  await named(page).waitFor();
  await turn(page, 'harbor');
  await page.keyboard.press('ArrowRight');
  await expect(step(page)).toHaveText('Signed in');
  const left = page.url();
  await turn(page, 'lantern');
  await expect(page.locator('a.listed')).toHaveText([/Read the log/]);
  await turn(page, 'harbor');
  await expect(page).toHaveURL(left);
  await page.reload();
  await expect(step(page)).toHaveText('Signed in');
  await page.goto('/');
  await expect(page).toHaveURL(left);
});

test('[finding:switcher-lists-all] the switcher has every project, in the order of the groups of a list, each with its news in words; it finds by name, and Escape closes it', async ({ page }) => {
  await desk(page, 'harbor');
  await expect(which(page).getByRole('img', { name: 'Another project has something new' })).toBeVisible();
  await page.keyboard.press('g');
  await picture(page, '[step:打开项目列表]');
  await expect(projects(page)).toHaveText([
    /pilot\s*An agent waits · 1 text item · 1 acted on · 1 changed/,
    /compass\s*An agent waits$/,
    /harbor/,
    /almanac/,
    /beacon/,
    /lantern/,
    /ledger/,
  ]);
  await expect(page.locator('#projects [aria-current]')).toContainText('harbor');
  await page.keyboard.type('bea');
  await expect(projects(page)).toHaveText([/beacon/]);
  await page.keyboard.press('Escape');
  await expect(page.locator('#projects')).toBeHidden();
  await expect(which(page)).toContainText('harbor');
});

test('[finding:switcher-names-whole] on a phone, much news leaves a project its name, whole', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await open(page, at('harbor'));
  await which(page).click();
  const name = projects(page).filter({ hasText: 'An agent waits · 1 text item' }).locator('b');
  await expect(name).toBeVisible();
  expect(await name.evaluate((b) => b.scrollWidth - b.clientWidth)).toBe(0);
});

test('[finding:two-windows] two windows of one browser hold two projects, each on reload', async ({ page, context }) => {
  await desk(page, 'harbor');
  const other = await context.newPage();
  await desk(other, 'lantern');
  await page.reload();
  await other.reload();
  await expect(which(page)).toContainText('harbor');
  await expect(which(other)).toContainText('lantern');
});

test('[finding:nothing-new-opens] a project with nothing new is in the switcher, says so, and opens on its cards', async ({ page }) => {
  await desk(page, 'compass');
  await page.keyboard.press('g');
  await expect(projects(page).filter({ hasText: 'ledger' })).toContainText('Nothing new');
  await page.keyboard.press('Escape');
  await turn(page, 'ledger');
  await expect(page.locator('a.listed')).toHaveText([/screens/]);
});

test('[finding:opened-small] opened in a window with no size yet, as a tab behind others may be, the desk shows a card once it has one', async ({ page }) => {
  await page.setViewportSize({ width: 1, height: 1 });
  await open(page, '/?project=5');
  await which(page).waitFor({ state: 'attached' });
  await page.setViewportSize(reader.viewport);
  await expect(named(page)).toHaveText('Read the log');
});

// The list.

const aligned = (page: Page) => page.locator('.list details.group', { hasText: 'Aligned' });

/** The list from its top: each thing on it by its name, a group's with its count, folded or not. */
const order = (page: Page) =>
  page.locator('.list').evaluate((list) => {
    const said = [...list.querySelectorAll('p.awaited b, .group h2, .group > summary, a.listed .name')];
    return said.map((one) => one.textContent!.trim().replace(/\s+/g, ' '));
  });

// The pilot project's, whose flow file has its flows in another order.
const LIST = [
  'An agent waits',
  'Text to agree on',
  'Your comments, acted on 1',
  'Share a chart',
  'Changed since you looked 1',
  'Measure a depth',
  'Never looked at 1',
  'Mark a buoy',
  'Looked at 2',
  'Read a chart',
  'Fold a chart',
  'Aligned 1',
  'Plot a course',
  'Deleted 1 flow, 1 picture',
  'Clashes 1',
  'Two pictures at one path',
];

test('[finding:list-by-group] the list has what is asked first, then each card in its group, the aligned folded, the deleted and the clashes last', async ({ page }) => {
  await desk(page, 'pilot');
  await picture(page, '[step:打开一个项目]');
  expect(await order(page)).toEqual(LIST);
  await expect(listed(page, 'Plot a course')).toBeHidden();
  await expect(listed(page, 'Two pictures at one path')).toBeHidden();
  await aligned(page).locator('summary').click();
  await expect(listed(page, 'Plot a course')).toContainText('2 steps, 2 aligned');
  await picture(page, '[step:展开已对齐的]');
});

test('[finding:opens-on-its-step] each card opens on the step that put it in its group, by its row, by J, and by its own address', async ({ page }) => {
  await desk(page, 'pilot');
  // The first card, not the text items above it.
  await expect(named(page)).toHaveText('Share a chart');
  await expect(step(page)).toHaveText('Chart sent');
  await page.keyboard.press('j');
  await expect(named(page)).toHaveText('Measure a depth');
  await expect(step(page)).toHaveText('Depth shown');
  await listed(page, 'Mark a buoy').click();
  await expect(step(page)).toHaveText('Buoy marked');
  await open(page, `${at('pilot')}&card=flow%3ARead+a+chart`);
  await expect(step(page)).toHaveText('Close in');
  await page.keyboard.press('ArrowLeft');
  await page.reload();
  await expect(step(page)).toHaveText('Whole chart');
});

test('[finding:no-pass] neither the desk nor a batch no agent waits on offers a pass; the batch one waits on does', async ({ page }) => {
  const verdicts = page.getByRole('button', { name: /^(Pass|Needs change)/ });
  await desk(page, 'pilot');
  await expect(verdicts).toHaveCount(0);
  await open(page, `${at('pilot')}&card=clashes`);
  await expect(named(page)).toHaveText('Two pictures at one path');
  await expect(verdicts).toHaveCount(0);
  await open(page, '/?batch=2');
  await named(page).waitFor();
  await expect(verdicts).toHaveCount(0);
  await desk(page, 'compass');
  await page.getByRole('link', { name: 'An agent waits' }).click();
  await expect(verdicts.first()).toBeVisible();
});

// A flow walked, and a picture against one before it.

test('[finding:walk-by-keys] from the first page, by keys alone, a flow is walked, and the next card opened', async ({ page }) => {
  await desk(page, 'harbor');
  await expect(named(page)).toHaveText("Check today's tide");
  await page.keyboard.press('ArrowRight');
  await expect(step(page)).toHaveText('Signed in');
  await expect(page.locator('.work .view figcaption')).toHaveText([/^This version, v3/]);
  await picture(page, '[step:走到有改动的一步]');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowDown');
  await expect(step(page)).toHaveText('Empty');
  await picture(page, '[step:看这一步的其他状态]');
  await page.keyboard.press('j');
  await expect(named(page)).toHaveText('Set an alert');
  await expect(listed(page, 'Set an alert')).toHaveAttribute('aria-current', 'true');
  await page.keyboard.press('k');
  await expect(named(page)).toHaveText("Check today's tide");
});

test("[finding:place-kept] a picture's address keeps its place on reload and Back", async ({ page }) => {
  await desk(page, 'harbor');
  await page.keyboard.press('ArrowRight');
  await expect(page).toHaveURL(/step=2/);
  await page.reload();
  await expect(step(page)).toHaveText('Signed in');
  await page.goBack();
  await expect(step(page)).toHaveText('Open');
});

/** The compass project's card, at its picture `name`. */
const shot = async (page: Page, name: string) => {
  await desk(page, 'compass');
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
  await picture(page, '[step:把基线并排放在旁边]');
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
  await picture(page, '[step:按住看之前]');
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

test('[finding:open-is-whole] the picture open, the baseline beside it and the one held in its place are each the whole picture', async ({ page }) => {
  // A phone's, 1206 pixels wide and drawn 402: a thumbnail would be sharp.
  await open(page, `${at('harbor')}&card=flow%3ACheck+today%27s+tide&step=2`);
  await page.keyboard.press('b');
  await page.locator('.work .view > figure').nth(1).waitFor();
  await page.keyboard.down('h');
  await page.locator('.work .place .was').waitFor();
  const asked = await page.locator('.work .view .place img').evaluateAll((all) => all.map((img) => img.getAttribute('src')));
  const whole = expect.stringMatching(/^\/blobs\/[0-9a-f]{64}$/);
  expect(asked).toEqual([whole, whole, whole]);
});

test('[finding:full-width] a picture taller than the window keeps its full width, and its area scrolls to its end', async ({ page }) => {
  await desk(page, 'harbor');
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

test('[finding:arrows-scroll-without-states] ArrowUp and ArrowDown scroll normally on single-state tall pictures and text items', async ({ page }) => {
  await desk(page, 'harbor');
  const stage = page.locator('.work .stage');
  await stage.locator('.about h2').click();
  await page.keyboard.press('ArrowDown');
  await expect.poll(() => stage.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
  const afterDown = await stage.evaluate((el) => el.scrollTop);
  await page.keyboard.press('ArrowUp');
  await expect.poll(() => stage.evaluate((el) => el.scrollTop)).toBeLessThan(afterDown);
  await page.setViewportSize({ width: 1440, height: 420 });
  await page.locator('a.listed', { hasText: 'Text to agree on' }).click();
  const texts = page.locator('.work .texts');
  await texts.locator('h2').first().click();
  await page.keyboard.press('ArrowDown');
  await expect.poll(() => texts.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
});

/** A version of the picture shown, in its list of them. */
const version = (page: Page, seq: number) => page.locator('.versions button', { has: page.locator('b', { hasText: `v${seq}` }) });
test('[finding:compare-any] a picture is compared with any of its versions, held or side by side, until another is opened', async ({ page }) => {
  await open(page, `${at('harbor')}&card=flow%3ACheck+today%27s+tide&step=2`);
  await expect(page.locator('.versions li')).toHaveText([/^v3.*ago\s*Shown$/, /^v2.*ago\s*Compared with$/, /^v1.*ago$/]);
  await version(page, 1).click();
  await expect(version(page, 1)).toContainText('Compared with');
  await expect(version(page, 2)).not.toContainText('Compared with');
  await loaded(page, '.place .was');
  await expect(page.locator('.place .was')).toBeHidden();
  await page.keyboard.down('h');
  await expect(page.locator('.place .was')).toBeVisible();
  await expect(page.locator('.view [data-was]')).toHaveAttribute('data-was', 'Earlier version, v1');
  await page.keyboard.up('h');
  await expect(page.locator('.place .was')).toBeHidden();
  await page.keyboard.press('b');
  await expect(page.locator('.view figcaption')).toHaveText(['Earlier version, v1', 'This version, v3, en']);
  await loaded(page, '.view figure:first-child img');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowLeft');
  await expect(version(page, 2)).toContainText('Compared with');
  await expect(page.locator('.view figcaption').first()).toHaveText('Baseline, v2');
});

test('[finding:screen-change-shown] a changed picture shows its commit Screen-Change text over it, and one with none says so', async ({ page }) => {
  await desk(page, 'pilot');
  await expect(page.locator('.work .changes h3')).toHaveText('What changed since v1');
  await expect(page.locator('.work .changes p')).toHaveText(['The screen names the mate the chart was sent to.']);
  await listed(page, 'Measure a depth').click();
  await expect(page.locator('.work .changes p')).toHaveText([
    'The depth at low water now stands first, over the channels, so it is read without looking for it.',
  ]);
  await open(page, `${at('harbor')}&card=flow%3ACheck+today%27s+tide&step=2`);
  await expect(page.locator('.work .changes h3')).toHaveText('What changed since v2');
  await expect(page.locator('.work .changes p')).toHaveText(['No agent said what changed.']);
});

// What is shown of every picture: wide or narrow, light or dark.

const path = (page: Page) => page.locator('.work .about .path');
const choose = async (page: Page, name: string) => {
  await page.getByRole('button', { name, exact: true }).click();
  await page.getByRole('button', { name, exact: true, pressed: true }).waitFor();
  await path(page).waitFor();
};
/** The log's card, at its step `name`. */
const log = async (page: Page, name: string) => {
  await desk(page, 'lantern');
  await page.locator('.work .run button', { hasText: name }).click();
  await path(page).waitFor();
};

// The choice is the store's, so each test begins and ends as before any.
test.afterEach(async ({ request }) => {
  await request.post('/api/display', { data: { command: 'display', width: 'wide', appearance: 'light', theme: 'system', language: 'en' } });
  await request.post('/api/languages', { data: { command: 'languages', choose: [] } });
});

test('[finding:switch-keeps-place] wide and light first; switched to Narrow, then Dark, the same step and state in each, and no list of the combinations', async ({ page }) => {
  await log(page, 'Archive');
  await expect(path(page)).toHaveText('render/wide-light/archive-years.png');
  await choose(page, 'Narrow');
  await expect(step(page)).toHaveText('Archive');
  await expect(path(page)).toHaveText('render/narrow-light/archive-years.png');
  await choose(page, 'Dark');
  await expect(step(page)).toHaveText('Archive');
  await expect(path(page)).toHaveText('render/narrow-dark/archive-years.png');
  await expect(page.locator('.work .about')).not.toContainText('Also drawn in');
  await picture(page, '[step:换成深色]');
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

test("[finding:desk-theme] on a system in the dark the desk is turned light in place by the button beside the project's name, kept on reload and in another browser, its pictures the same", async ({ page, browser, baseURL }) => {
  const ground = (page: Page) => page.locator('body');
  const [light, dark] = ['rgb(227, 229, 232)', 'rgb(32, 35, 39)'];
  await page.emulateMedia({ colorScheme: 'dark' });
  await log(page, 'Archive');
  await expect(ground(page)).toHaveCSS('background-color', dark);
  await page.getByRole('button', { name: 'Light desk' }).click();
  await expect(ground(page)).toHaveCSS('background-color', light);
  await expect(path(page)).toHaveText('render/wide-light/archive-years.png');
  await page.reload();
  await expect(ground(page)).toHaveCSS('background-color', light);
  const other = await browser.newContext({ ...reader, baseURL, colorScheme: 'dark' });
  const second = await other.newPage();
  await log(second, 'Archive');
  await expect(ground(second)).toHaveCSS('background-color', light);
  await second.getByRole('button', { name: 'Dark desk' }).click();
  await expect(ground(second)).toHaveCSS('background-color', dark);
  await other.close();
});

test("[finding:desk-in-chinese] the desk is turned to Chinese at the step open by the button beside the project's name, kept on reload, what agents wrote and the pictures as they were; and back", async ({ page }) => {
  const turn = async (to: string, back: string) => {
    await page.getByRole('button', { name: to, exact: true }).click();
    await page.getByRole('button', { name: back, exact: true }).waitFor();
    await path(page).waitFor();
  };
  await desk(page, 'pilot');
  await expect(named(page)).toHaveText('Share a chart');
  const [left, shown] = [page.url(), await path(page).textContent()];
  await turn('中文', 'English');
  await picture(page, '[step:把桌面换成中文]');
  await page.reload();
  await expect(page).toHaveURL(left);
  await expect(path(page)).toHaveText(shown!);
  await expect(named(page)).toHaveText('Share a chart');
  await expect(page.locator('.list section.group h2').first()).toHaveText(/你的评论，已处理/);
  await expect(listed(page, 'Share a chart').locator('.counts')).toHaveText('2 个步骤，0 个已对齐');
  await expect(page.locator('.work .remark').first()).toContainText(/已处理，v1，\d+ 小时前/);
  await expect(page.locator('.work .level .amount')).toHaveText(/^改动了 [\d.]+%$/);
  await expect(page.locator('.work .changes h3')).toHaveText(/^自 v\d+ 以来改了什么$/);
  await turn('English', '中文');
  await expect(page.locator('.list section.group h2').first()).toHaveText(/Your comments, acted on/);
});

test('[finding:only-in-dark] a state drawn only in the dark shows with light chosen, and says so', async ({ page }) => {
  await log(page, 'Entry');
  await page.keyboard.press('ArrowDown');
  await expect(path(page)).toHaveText('render/wide-dark/entry-night.png');
  await expect(page.locator('.work .about')).toContainText('Only in dark');
  await choose(page, 'Dark');
  await expect(step(page)).toHaveText('Night');
  await expect(page.locator('.work .about')).not.toContainText('Only in');
});

test('[finding:languages-chosen-and-folded] choosing languages in the picker shows only them and folds other-language variants until unfolded', async ({ page }) => {
  await desk(page, 'harbor');
  const picker = page.locator('details.languages');
  await expect(picker.locator('summary')).toHaveText('Languages: all');
  await expect(page.locator('.work .about details.folded')).toHaveCount(0);
  await picker.locator('summary').click();
  await picker.locator('input[value="en"]').check();
  await picker.getByRole('button', { name: 'Show these' }).click();
  await expect(picker.locator('summary')).toHaveText('Languages: en');
  await expect(path(page)).toHaveText('render/en-light/home-start.png');
  const folded = page.locator('.work .about details.folded');
  await expect(folded.locator('summary')).toHaveText('1 picture in other languages');
  await folded.locator('summary').click();
  await folded.getByRole('button', { name: 'ja' }).click();
  await expect(path(page)).toHaveText('render/ja-light/home-start.png');
  await page.reload();
  await expect(folded).toHaveAttribute('open', '');
});

// What no test draws any more, and two pictures at one path.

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
  await picture(page, '[step:看已删除的画面]');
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

test('[finding:clash-says-fix] the clashes are one folded row, last, and open as pairs that say what to fix, with no verdict', async ({ page }) => {
  await desk(page, 'harbor');
  const clashes = page.locator('.list details.group').last();
  await clashes.locator('summary', { hasText: 'Clashes' }).click();
  await clashes.locator('a.listed').click();
  await expect(named(page)).toHaveText('Two pictures at one path');
  await expect(page.getByRole('button', { name: 'Side by side' })).toHaveCount(0);
  await expect(page.locator('.work .view figcaption')).toHaveText([/^Baseline/, /^This version/]);
  await expect(page.locator('.work .head')).toContainText('Give each variant set a path of its own');
  await expect(page.locator('.work .about')).toContainText(/Rendered .*, measured against /);
  await expect(page.locator('.work .verdicts')).toHaveCount(0);
  await picture(page, '[step:看一处冲突]');
});

test('[finding:ui-errors-shown] failed display, languages, and deleted requests render error feedback in place, and deleted retries on re-unfold', async ({ page }) => {
  await log(page, 'Archive');
  await page.route('**/api/display', (route) =>
    route.fulfill({ status: 500, contentType: 'application/json', body: '{"error": "display store busy"}' }),
  );
  await page.getByRole('button', { name: 'Narrow', exact: true }).click();
  await expect(page.locator('.switches .display output')).toHaveText('display store busy');
  await expect(page.getByRole('button', { name: 'Narrow', exact: true })).toHaveAttribute('aria-pressed', 'false');

  await desk(page, 'harbor');
  await page.route('**/api/languages', (route) =>
    route.fulfill({ status: 500, contentType: 'application/json', body: '{"error": "languages locked"}' }),
  );
  const picker = page.locator('details.languages');
  await picker.locator('summary').click();
  await picker.getByRole('button', { name: 'Show these' }).click();
  await expect(picker.locator('output')).toHaveText('languages locked');

  await desk(page, 'beacon');
  await page.route('**/api/projects/*/deleted', (route) => route.fulfill({ status: 500, body: 'unavailable' }), { times: 1 });
  await deleted(page).locator('summary').click();
  await expect(deleted(page).locator('li.reason')).toHaveText('Not read: 500');
  await deleted(page).locator('summary').click();
  await deleted(page).locator('summary').click();
  await expect(deleted(page).locator('a.listed')).toHaveCount(9);
});

// What counts as a look.

const SECOND = 1000;
const MINUTE = 60 * SECOND;
/** Another step and back: the picture opened anew. */
const again = async (page: Page) => {
  await page.keyboard.press('ArrowRight');
  await loaded(page);
  await page.keyboard.press('ArrowLeft');
  await loaded(page);
};
/** Whether the page's window is in front, as a browser tells it. */
const front = (page: Page, is: boolean) =>
  page.evaluate((is) => {
    document.hasFocus = () => is;
    dispatchEvent(new Event(is ? 'focus' : 'blur'));
  }, is);

test('[finding:look-none] left sooner, behind another window, or only small in the list, a picture is not looked at', async ({ page }) => {
  const looks = await person(page);
  await page.goto(at('harbor'));
  await loaded(page);
  await page.clock.runFor(1.9 * SECOND);
  await page.keyboard.press('ArrowRight');
  await expect(step(page)).toHaveText('Signed in');
  await loaded(page);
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

test('[finding:look-not-sent] a look that cannot be sent disturbs nothing, and a browser driven by automation sends none', async ({ page, context }) => {
  const wrong: string[] = [];
  page.on('pageerror', (error) => wrong.push(error.message));
  await person(page);
  await page.route('**/api/look', (route) => route.abort());
  await page.goto(`${at('lantern')}&card=flow%3ARead+the+log&step=1`);
  await loaded(page);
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
  await loaded(driven);
  await driven.clock.runFor(MINUTE);
  expect([wrong, sent]).toEqual([[], 0]);
});

test('[finding:close-up] a small change is enlarged, before over now; a new picture and a whole change are not', async ({ page }) => {
  const close = page.locator('.work .close');
  // Each looked at before it changed: what is new to a person has no change.
  for (const name of ['warnings', 'welcome']) {
    await shot(page, name);
    const image = Number(await page.locator('.work .annotate').getAttribute('data-image'));
    await page.request.post('/api/look', { data: { command: 'look', image, version: 1, at: NOW / 1000 - 86400 } });
  }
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

test('[finding:look-counted] a picture open 2 seconds is looked at once, 10 minutes later not again, 31 minutes later once more', async ({ page }) => {
  const looks = await person(page);
  await page.goto(at('lantern'));
  await loaded(page);
  await page.clock.runFor(2 * SECOND);
  await expect.poll(() => looks.map((one) => one.looks)).toEqual([1]);
  await picture(page, '[step:看一张画面]');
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

test('[finding:look-at-new-version] a new version seen within the 30 minutes is the one last looked at, though not counted', async ({ page, request }) => {
  const looks = await person(page);
  await page.goto(`${at('harbor')}&card=flow%3ACheck+today%27s+tide&step=2`);
  await loaded(page);
  const shown = await page.locator('.work .annotate').evaluate((frame: HTMLElement) => ({ ...frame.dataset }));
  const image = Number(shown.image);
  // Its version before, looked at 10 minutes ago.
  const before = { command: 'look', image, version: 2, at: NOW / 1000 - 600 };
  await request.post('/api/look', { data: before });
  await page.clock.runFor(2 * SECOND);
  await expect.poll(() => looks).toEqual([{ image, looks: 1, version: 3 }]);
});

test('[finding:changed-stays] a picture changed since the last look is compared with that version for as long as it is open, and once left is no longer marked', async ({ page, request }) => {
  const looks = await person(page);
  const address = `${at('compass')}&card=directory%3Ashots&step=2`;
  await page.goto(address);
  const image = Number(await page.locator('.work .annotate').getAttribute('data-image'));
  for (const day of [5, 4, 3]) await request.post('/api/look', { data: { command: 'look', image, version: 1, at: NOW / 1000 - day * 86400 } });
  await page.goto(address);
  await loaded(page);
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
  await picture(page, '[step:看一张你看过后有改动的画面]');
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

test('[finding:list-holds-still] looks move no card while the list is read: the next load does', async ({ page }) => {
  const looks = await person(page);
  await page.goto(`${at('pilot')}&card=flow%3AMark+a+buoy`);
  await expect(step(page)).toHaveText('Buoy marked');
  const image = page.locator('.annotate img');
  await expect.poll(() => image.evaluate((one: HTMLImageElement) => one.naturalWidth)).toBeGreaterThan(0);
  await page.clock.runFor(2500);
  await expect.poll(() => looks.length).toBe(1);
  await page.keyboard.press('ArrowLeft');
  await expect(listed(page, 'Mark a buoy').locator('.pips .dot').last()).toHaveAttribute('aria-label', 'Looked at');
  expect(await order(page)).toEqual(LIST);
  await page.reload();
  await named(page).waitFor();
  const moved = await order(page);
  expect(moved).not.toContain('Never looked at 1');
  expect(moved.slice(moved.indexOf('Looked at 3'), moved.indexOf('Aligned 1'))).toEqual(['Looked at 3', 'Read a chart', 'Fold a chart', 'Mark a buoy']);
});

// Last: it adds a project, which the tests of the switcher would list.
test('[finding:small-sharp-at-2x] on a 1x screen too, the strip asks for the least width sharp at 2x', async ({ page, baseURL }) => {
  const { cwd, env } = repository('panorama', 'main');
  await page.setViewportSize({ width: 1600, height: 400 });
  await page.setContent('<h1>Panorama</h1>');
  await page.screenshot({ path: join(cwd, 'bay.png') });
  const added = JSON.parse(execFileSync(LIGHTBOX, ['add', 'bay.png', '--submitter', 'panorama agent', '--server', baseURL!], { cwd, env, encoding: 'utf8' }));
  rmSync(cwd, { recursive: true, force: true });
  await page.setViewportSize(reader.viewport);
  await open(page, `/?batch=${added.batch}`);
  // Four times as wide as its 88 pixels of height: 352, 704 at 2x, and 832 is the least offered that has them.
  const small = page.locator('.work .run img');
  await expect(small).toHaveAttribute('src', `/thumbnails/${added.images[0].sha256}/832`);
});

test('[finding:screen-change-earlier-version] switching comparison to an earlier version shows every Screen-Change commit text since that version', async ({ page, baseURL }) => {
  const { cwd, env } = repository('chartbook', 'main');
  const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=a', '-c', 'user.email=a@example.test', ...args], { cwd, env });
  const add = () => JSON.parse(execFileSync(LIGHTBOX, ['add', 'card.png', '--submitter', 'chartbook agent', '--server', baseURL!], { cwd, env, encoding: 'utf8' }));
  await page.setViewportSize({ width: 640, height: 360 });
  await page.setContent('<main style="padding:24px;background:#fff"><h1>Harbour</h1></main>');
  await page.screenshot({ path: join(cwd, 'card.png') });
  add();
  git('commit', '-q', '--allow-empty', '-m', 'wider title\n\nScreen-Change: card.png: Widened the harbour title.');
  await page.setContent('<main style="padding:24px;background:#eef"><h1>Harbour — Full Name</h1></main>');
  await page.screenshot({ path: join(cwd, 'card.png') });
  add();
  git('commit', '-q', '--allow-empty', '-m', 'tide table\n\nScreen-Change: card.png: Moved the tide table above the fold.');
  await page.setContent('<main style="padding:24px;background:#dfd"><h1>Harbour — Full Name</h1><p>High tide 06:14</p></main>');
  await page.screenshot({ path: join(cwd, 'card.png') });
  const third = add();
  rmSync(cwd, { recursive: true, force: true });

  await page.setViewportSize(reader.viewport);
  await open(page, `/?batch=${third.batch}`);
  await expect(page.locator('.work .changes h3')).toHaveText('What changed since v2');
  await expect(page.locator('.work .changes p')).toHaveText(['Moved the tide table above the fold.']);
  await version(page, 1).click();
  await expect(page.locator('.work .changes h3')).toHaveText('What changed since v1');
  await expect(page.locator('.work .changes p')).toHaveText([
    'Moved the tide table above the fold.',
    'Widened the harbour title.',
  ]);
});
