import { expect, test, type Page } from '@playwright/test';
import { at, desk, open, person, picture, reader } from './walk';

test.use(reader);
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(90_000);

const named = (page: Page) => page.locator('.work .head h1');
const step = (page: Page) => page.locator('.work .about h2');
const listed = (page: Page, name: string) => page.locator('a.listed', { hasText: name });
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
  await picture(page, '[step:Open a project]');
  expect(await order(page)).toEqual(LIST);
  await expect(listed(page, 'Plot a course')).toBeHidden();
  await expect(listed(page, 'Two pictures at one path')).toBeHidden();
  await aligned(page).locator('summary').click();
  await expect(listed(page, 'Plot a course')).toContainText('2 steps, 2 aligned');
  await picture(page, '[step:Unfold the aligned]');
});

test('[finding:opens-on-its-step] each card opens on the step that put it in its group, by its row, by J, and by its own address', async ({ page }) => {
  await desk(page, 'pilot');
  // The first card, not the text items above it.
  await expect(named(page)).toHaveText('Share a chart');
  await expect(step(page)).toHaveText('Chart sent');
  await page.keyboard.press('j');
  await expect(named(page)).toHaveText('Measure a depth');
  await expect(step(page)).toHaveText('Depth shown');
  await picture(page, '[step:Open a changed flow]');
  await listed(page, 'Mark a buoy').click();
  await expect(step(page)).toHaveText('Buoy marked');
  await open(page, `${at('pilot')}&card=flow%3ARead+a+chart`);
  await expect(step(page)).toHaveText('Close in');
  await page.keyboard.press('ArrowLeft');
  await page.reload();
  await expect(step(page)).toHaveText('Whole chart');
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

test('[finding:no-pass] neither the desk nor a batch no agent waits on offers a pass; the batch one waits on does', async ({ page }) => {
  const verdicts = page.getByRole('button', { name: /^(Pass|Needs change)/ });
  await desk(page, 'pilot');
  await expect(verdicts).toHaveCount(0);
  await open(page, `${at('pilot')}&card=clashes`);
  await expect(named(page)).toHaveText('Two pictures at one path');
  await expect(verdicts).toHaveCount(0);
  await open(page, '/batches/2');
  await page.getByRole('button', { name: 'Write a summary' }).waitFor();
  await expect(page.locator('.verdicts').first()).toBeAttached();
  await expect(verdicts).toHaveCount(0);
  await desk(page, 'compass');
  await page.getByRole('link', { name: 'An agent waits' }).click();
  await expect(verdicts.first()).toBeVisible();
});
