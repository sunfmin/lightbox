import { expect, test, type Page } from '@playwright/test';
import { open, picture, reader } from './walk';

test.use(reader);

const signedIn = (page: Page) => page.locator('li.step', { hasText: 'Signed in' }).locator('figure a').first();

/** A point of this version commented on, and kept in the review being written. */
const comment = async (page: Page, text: string) => {
  await page.locator('.annotate img').click({ position: { x: 200, y: 60 } });
  await page.getByLabel('A comment on this point').fill(text);
  await page.getByRole('button', { name: 'Save' }).click();
  await page.locator('ol.draft li', { hasText: text }).waitFor();
};

test('[finding:unchanged-folded] a batch shows what it changed, the unchanged folded away', async ({ page }) => {
  await open(page, '/');
  await page.getByRole('link', { name: 'every project' }).click();
  await page.getByRole('heading', { name: 'Projects' }).waitFor();
  await picture(page, '[step:Open the projects]');
  await page.getByRole('link', { name: 'example.test/fixtures/harbor' }).click();
  await page.getByRole('link', { name: '#2', exact: true }).waitFor();
  await picture(page, '[step:Pick a project]');
  await page.getByRole('link', { name: '#2', exact: true }).click();
  await page.getByRole('heading', { name: 'Review of batch #2' }).waitFor();
  await picture(page, '[step:Open a batch]');
  await expect(page.getByText('unchanged, folded away')).toBeVisible();
  await page.getByRole('link', { name: 'show them' }).click();
  await expect(page.getByRole('link', { name: 'Only the new and changed' })).toBeVisible();
});

test('[finding:review-filed] a comment and a verdict go in the review of the batch, filed as an issue', async ({ page }) => {
  await open(page, '/batches/2');
  await signedIn(page).click();
  await page.locator('canvas.diff').waitFor();
  await page.locator('figure output', { hasText: 'pixels differ' }).waitFor();
  await picture(page, '[step:Compare]');
  await comment(page, 'The title sits too high');
  await page.locator('#review select.verdict').selectOption('needs_change');
  await page.getByPlaceholder("The review's summary").fill('One more pass on the header.');
  await picture(page, '[step:Comment]');
  await page.goto('/batches/2?all=1');
  await page.getByRole('button', { name: 'Submit the review' }).click();
  await expect(page.locator('output.said')).toHaveText(/^Submitted: review #\d+, filed as harbor#41\.$/);
  await page.locator('#review').scrollIntoViewIfNeeded();
  await picture(page, '[step:Submit]');
  await signedIn(page).click();
  await expect(page.locator('ol.comments')).toContainText('The title sits too high');
});

test("[finding:history-keeps-the-batch] a comment made by way of an image's history is in the batch's review", async ({ page }) => {
  await open(page, '/batches/2');
  await signedIn(page).click();
  await page.getByRole('navigation').getByRole('link', { name: 'home-signed-in.png' }).click();
  const second = page.locator('figure', { hasText: 'v2 from batch' });
  await second.waitFor();
  await picture(page, "[step:Open an image's history]");
  await second.locator('a', { has: page.locator('img') }).click();
  await comment(page, 'The card could be one line');
  await page.goto('/batches/2');
  await expect(page.locator('output.drafted')).toHaveText('1 comment written so far.');
});
