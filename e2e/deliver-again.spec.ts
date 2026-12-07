import { expect, test, type Page } from '@playwright/test';
import { open, picture, reader } from './walk';

test.use(reader);

const review = (page: Page) => page.locator('ol.reviews li', { hasText: 'The empty state needs a way forward.' });

test('[finding:undelivered-says-why] a review that reached no issue says why', async ({ page }) => {
  await open(page, '/projects');
  await page.getByRole('link', { name: 'example.test/fixtures/ledger' }).click();
  await page.getByRole('link', { name: '#4', exact: true }).waitFor();
  await picture(page, '[step:Pick a project]');
  await page.getByRole('link', { name: '#4', exact: true }).click();
  await review(page).scrollIntoViewIfNeeded();
  await picture(page, '[step:Deliver again]');
  await expect(review(page)).toContainText('has the origin example.test/fixtures/ledger');
});

test('[finding:delivered-again] once its project has a checkout, delivered again it becomes an issue', async ({ page }) => {
  await open(page, '/batches/4');
  await review(page).getByRole('button', { name: 'Deliver again' }).click();
  await expect(review(page)).toContainText('delivered as the issue ledger#41');
  await expect(review(page).getByRole('button')).toHaveCount(0);
});
