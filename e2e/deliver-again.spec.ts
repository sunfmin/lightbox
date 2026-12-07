import { expect, test, type Page } from '@playwright/test';
import { open, picture, reader, receipt } from './walk';

test.use(reader);

const review = (page: Page) => page.locator('#reviews li', { hasText: 'The empty state needs a way forward.' });
const WHY = 'has the origin example.test/fixtures/ledger';

test('[finding:undelivered-says-why] a review that reached no issue says why', async ({ page }) => {
  await open(page, '/projects');
  await page.getByRole('link', { name: 'example.test/fixtures/ledger' }).click();
  await page.getByRole('link', { name: '#4', exact: true }).waitFor();
  await picture(page, '[step:Pick a project]');
  await page.getByRole('link', { name: '#4', exact: true }).click();
  await review(page).scrollIntoViewIfNeeded();
  await picture(page, '[step:Deliver again]');
  await expect(review(page)).toContainText(WHY);
});

test('[finding:receipt-says-why] its receipt says no agent has it, and why', async ({ page }) => {
  await open(page, '/batches/4');
  await review(page).getByRole('link', { name: 'What you submitted' }).click();
  await receipt(page).waitFor();
  await picture(page, '[step:Open its receipt]');
  await expect(receipt(page)).toContainText('No agent has this review yet.');
  await expect(receipt(page)).toContainText(WHY);
});

test('[finding:delivered-again] once its project has a checkout, delivered again it becomes an issue', async ({ page }) => {
  await open(page, '/batches/4');
  await review(page).getByRole('button', { name: 'Deliver again' }).click();
  await expect(review(page)).toContainText(/delivered as the issue ledger#\d+/);
  await expect(review(page).getByRole('button')).toHaveCount(0);
});
