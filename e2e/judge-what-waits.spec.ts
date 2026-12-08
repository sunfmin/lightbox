import { expect, test, type Page } from '@playwright/test';
import { desk, open, picture, reader, receipt } from './walk';

test.use(reader);
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(120_000);

const named = (page: Page) => page.locator('.work .head h1');
const column = (page: Page) => page.getByRole('complementary', { name: 'Your review' });
const send = async (page: Page) => {
  await column(page).getByRole('button', { name: /^Send/ }).click();
  await receipt(page).waitFor();
};

test('[finding:awaited-first] at no project of its own, lightbox opens the one an agent waits on, the review it waits for at the top', async ({ page }) => {
  await open(page, '/');
  await named(page).waitFor();
  await picture(page, '[step:Open lightbox]');
  await expect(page.locator('.switcher .which b')).toHaveText('pilot');
  await expect(page.locator('.switcher + .awaited')).toContainText('An agent waits');
  await page.getByRole('link', { name: 'An agent waits' }).click();
  await expect(page.getByRole('heading', { name: 'Batch #13', exact: true })).toBeVisible();
});

test('[finding:awaited-judged] each picture of the batch an agent waits on takes a verdict, and sent, the agent has it', async ({ page }) => {
  await open(page, '/batches/13');
  await page.getByRole('button', { name: 'Pass', exact: true }).first().click();
  await expect(column(page).locator('.record')).toContainText('Pass');
  await picture(page, '[step:Judge the batch an agent waits on]');
  await send(page);
  await expect(receipt(page)).toContainText('Taken by the agent that was waiting for this review');
});

test('[finding:awaited-line-leaves] once the review an agent waits on is sent, the desk no longer says one waits', async ({ page }) => {
  await desk(page, 'compass');
  await page.locator('.work .annotate img').click({ position: { x: 120, y: 80 } });
  await page.getByPlaceholder('A comment on this point').fill('Say which harbour');
  await page.getByRole('button', { name: 'Save' }).click();
  await send(page);
  await expect(receipt(page)).toContainText('Taken by the agent that was waiting for this review');
  await expect(page.locator('.list .awaited')).toHaveCount(0);
});

test('[finding:texts-judged] text items are read and judged on the desk, sent as one review, and their row is ticked', async ({ page }) => {
  await desk(page, 'harbor');
  const row = page.locator('a.listed', { hasText: 'Text to agree on' });
  await expect(row.locator('.many')).toHaveText('2');
  await row.click();
  const item = (text: string) => page.locator('.work article', { hasText: text });
  await expect(item('The tides say which harbour')).toContainText('the list names no harbour');
  await picture(page, '[step:Read the text to agree on]');
  await item('The tides say which harbour').getByRole('button', { name: 'Accept' }).click();
  await item('An alert can be turned off').getByRole('button', { name: 'Ignore' }).click();
  await expect(column(page)).toContainText('an ignore needs it');
  await page.keyboard.type('Alerts end by themselves');
  await expect(column(page).locator('.record.text')).toHaveText([/Accept/, /Ignore.*Alerts end by themselves/s]);
  await picture(page, '[step:Accept one, ignore another]');
  await send(page);
  await page.keyboard.press('Escape');
  await expect(row).toHaveClass(/judged/);
  await page.reload();
  await expect(row.locator('.many')).toHaveText('0');
  await expect(page.locator('.list details.judged summary')).toHaveText(/Judged\s*3/);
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
  await picture(page, '[step:Look at a clash]');
});

test('[finding:old-address] the address a project\'s inbox had opens the desk at that project', async ({ page }) => {
  await open(page, '/projects/6/inbox');
  await expect(page).toHaveURL(/\/\?project=6&card=texts$/);
  await expect(named(page)).toHaveText('Text to agree on');
  await expect(page.locator('.work article')).toContainText("A year's moons fit one page");
});
