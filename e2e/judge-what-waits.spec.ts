import { expect, test, type Page } from '@playwright/test';
import { open, picture, reader, receipt } from './walk';

test.use(reader);
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(120_000);

const project = (page: Page, name: string) =>
  page.locator('.list section.project', { has: page.getByRole('link', { name, exact: true }) });
const named = (page: Page) => page.locator('.work .head h1');
const column = (page: Page) => page.getByRole('complementary', { name: 'Your review' });
const send = async (page: Page) => {
  await column(page).getByRole('button', { name: /^Send/ }).click();
  await receipt(page).waitFor();
};

test('[finding:awaited-first] the project an agent waits on is first, the review it waits for before its cards', async ({ page }) => {
  await open(page, '/');
  await named(page).waitFor();
  await picture(page, '[step:Open lightbox]');
  const first = page.locator('.list section.project').first();
  await expect(first.locator('h2')).toHaveText('compass');
  await expect(first.locator('h2 + .awaited')).toContainText('An agent waits');
  await first.getByRole('link', { name: 'An agent waits' }).click();
  await expect(page.getByRole('heading', { name: 'Batch #7', exact: true })).toBeVisible();
});

test('[finding:awaited-line-leaves] once the review an agent waits on is sent, the desk no longer says one waits', async ({ page }) => {
  await open(page, '/');
  await project(page, 'compass').locator('a.listed').first().click();
  await page.locator('.work .annotate img').click({ position: { x: 120, y: 80 } });
  await page.getByPlaceholder('A comment on this point').fill('Say which harbour');
  await page.getByRole('button', { name: 'Save' }).click();
  await send(page);
  await expect(receipt(page)).toContainText('Taken by the agent that was waiting for this review');
  await expect(page.locator('.list .awaited')).toHaveCount(0);
});

test('[finding:texts-judged] text items are read and judged on the desk, sent as one review, and their row is ticked', async ({ page }) => {
  await open(page, '/');
  const row = project(page, 'harbor').locator('a.listed', { hasText: 'Text to agree on' });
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
  await expect(row).toHaveClass(/passed/);
  await page.reload();
  await expect(row).toHaveCount(0);
});

test('[finding:clash-judged] a clash opens as a pair that says what to fix, and takes a verdict', async ({ page }) => {
  await open(page, '/');
  const row = project(page, 'harbor').locator('a.listed', { hasText: 'Clashes' });
  await row.click();
  await expect(named(page)).toHaveText('Clashes');
  await expect(page.getByRole('button', { name: 'Side by side' })).toHaveCount(0);
  await expect(page.locator('.work .view figcaption')).toHaveText([/^Baseline/, /^This version/]);
  await expect(page.locator('.work .head')).toContainText('Give each variant set a path of its own');
  await expect(page.locator('.work .about')).toContainText(/Rendered .*, measured against /);
  await picture(page, '[step:Look at a clash]');
  await page.locator('.work .about').getByRole('button', { name: 'Needs change' }).click();
  await expect(column(page).locator('.record')).toContainText('Needs change');
  await send(page);
  await page.keyboard.press('Escape');
  await expect(row).toHaveClass(/passed/);
});

test('[finding:old-address] the address a project\'s inbox had opens the desk at that project', async ({ page }) => {
  await open(page, '/projects/6/inbox');
  await expect(page).toHaveURL(/\/\?project=6$/);
  await expect(named(page)).toHaveText('Text to agree on');
  await expect(page.locator('.work article')).toContainText("A year's moons fit one page");
});

test('[finding:nothing-waits] once everything is judged, the first page says nothing waits', async ({ page }) => {
  await open(page, '/');
  await named(page).waitFor();
  const waiting = page.locator('a.listed:not(.passed)');
  while (await waiting.count()) {
    const count = await waiting.count();
    const row = await waiting.first().elementHandle();
    await row!.click();
    const name = await named(page).textContent();
    if (name === 'Text to agree on' || name === 'Clashes') {
      for (const one of await page.locator('.work .verdicts button:first-child').all()) await one.click();
      await send(page);
      await page.keyboard.press('Escape');
    } else {
      await page.keyboard.press('p');
    }
    await expect(waiting).toHaveCount(count - 1);
  }
  await page.reload();
  await picture(page, '[step:Nothing waits]');
  await expect(page.getByText('Nothing waits for you')).toBeVisible();
  await expect(page.getByRole('link', { name: 'every project' })).toBeVisible();
});
