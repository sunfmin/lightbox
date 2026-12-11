import { expect, test } from '@playwright/test';
import { desk, panel, picture, reader, receipt } from './walk';

test.use(reader);
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(120_000);

test('[finding:judged-text-read] the text items judged are folded under their row, each with its verdict and its note', async ({ page }) => {
  await desk(page, 'harbor');
  const judged = page.locator('.list details.judged');
  await expect(judged.locator('summary')).toHaveText(/Judged\s*1/);
  await expect(judged.locator('li')).toHaveCount(0);
  await judged.locator('summary').click();
  await expect(judged.locator('li')).toHaveText([/A tide is told by a bell.*Ignore.*A harbour is loud enough/s]);
  await picture(page, '[step:读已判定的文本]');
});

test('[finding:note-without-verdict] typing a note on an unjudged text item without Accept or Ignore never sends an empty review', async ({ page }) => {
  await desk(page, 'harbor');
  await page.locator('a.listed', { hasText: 'Text to agree on' }).click();
  const submitted: string[] = [];
  page.on('request', (request) => {
    if (request.url().endsWith('/api/submit')) submitted.push(request.postData() ?? '');
  });
  const first = page.locator('.work article', { hasText: 'The tides say which harbour' });
  await first.getByPlaceholder('Why: an ignore needs it').fill('Needs clarification');
  const record = panel(page).locator('.record.text');
  await expect(record).toContainText('Choose Accept or Ignore');
  await expect(record.getByRole('button', { name: 'Accept' })).toBeVisible();
  await expect(record.getByRole('button', { name: 'Ignore' })).toBeVisible();
  await panel(page).getByRole('button', { name: /^Send/ }).click();
  await expect(panel(page)).toContainText('Not sent: Choose Accept or Ignore');
  expect(submitted).toEqual([]);
  await record.getByRole('button', { name: 'Remove' }).click();
  await expect(panel(page)).toBeHidden();
});

test('[finding:text-verdict-toggled] a text item verdict toggles in the review column with Ignore instead and Accept instead, and can be removed', async ({ page }) => {
  await desk(page, 'almanac');
  const item = page.locator('.work article', { hasText: "A year's moons fit one page" });
  await item.getByRole('button', { name: 'Accept' }).click();
  await expect(panel(page).locator('.record.text')).toContainText('Accept');
  await panel(page).getByRole('button', { name: 'Ignore instead' }).click();
  await expect(panel(page).locator('.record.text')).toContainText('Ignore');
  await expect(panel(page).locator('.record.text')).toContainText('an ignore needs it');
  await expect(item.getByRole('button', { name: 'Ignore' })).toHaveAttribute('aria-pressed', 'true');
  await panel(page).getByRole('button', { name: 'Accept instead' }).click();
  await expect(panel(page).locator('.record.text')).toContainText('Accept');
  await expect(item.getByRole('button', { name: 'Accept' })).toHaveAttribute('aria-pressed', 'true');
  await panel(page).getByRole('button', { name: 'Remove' }).click();
  await expect(panel(page)).toBeHidden();
});

test('[finding:texts-judged] text items are read and judged on the desk, sent as one review, and their row is ticked', async ({ page }) => {
  await desk(page, 'harbor');
  const row = page.locator('a.listed', { hasText: 'Text to agree on' });
  await expect(row.locator('.many')).toHaveText('2');
  await row.click();
  const item = (text: string) => page.locator('.work article', { hasText: text });
  await expect(item('The tides say which harbour')).toContainText('the list names no harbour');
  await picture(page, '[step:读待确认的文本]');
  await item('The tides say which harbour').getByRole('button', { name: 'Accept' }).click();
  await item('An alert can be turned off').getByRole('button', { name: 'Ignore' }).click();
  await expect(panel(page)).toContainText('an ignore needs it');
  await page.keyboard.type('Alerts end by themselves');
  await expect(panel(page).locator('.record.text')).toHaveText([/Accept/, /Ignore.*Alerts end by themselves/s]);
  await picture(page, '[step:接受一条，忽略另一条]');
  await panel(page).getByRole('button', { name: /^Send/ }).click();
  await receipt(page).waitFor();
  await picture(page, '[step:发送你的决定]');
  await page.keyboard.press('Escape');
  await expect(row).toHaveClass(/judged/);
  await page.reload();
  await expect(row.locator('.many')).toHaveText('0');
  await expect(page.locator('.list details.judged summary')).toHaveText(/Judged\s*3/);
});
