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
  await picture(page, '[step:Read what was judged]');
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
  await expect(panel(page)).toContainText('an ignore needs it');
  await page.keyboard.type('Alerts end by themselves');
  await expect(panel(page).locator('.record.text')).toHaveText([/Accept/, /Ignore.*Alerts end by themselves/s]);
  await picture(page, '[step:Accept one, ignore another]');
  await panel(page).getByRole('button', { name: /^Send/ }).click();
  await receipt(page).waitFor();
  await picture(page, '[step:Send what you decided]');
  await page.keyboard.press('Escape');
  await expect(row).toHaveClass(/judged/);
  await page.reload();
  await expect(row.locator('.many')).toHaveText('0');
  await expect(page.locator('.list details.judged summary')).toHaveText(/Judged\s*3/);
});
