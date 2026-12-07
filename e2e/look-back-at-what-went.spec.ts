import { expect, test } from '@playwright/test';
import { open, picture, reader } from './walk';

test.use(reader);

test('[finding:deleted-counted] a project says how much of it is no longer drawn', async ({ page }) => {
  await open(page, '/projects');
  await page.getByRole('link', { name: 'beacon', exact: true }).click();
  const deleted = page.getByRole('link', { name: 'Deleted' });
  await deleted.waitFor();
  await picture(page, '[step:Pick a project]');
  await expect(page.locator('p', { has: deleted })).toContainText('2 flows, 7 pictures, no longer drawn');
});

test('[finding:dropped-by] what went says the batch that dropped it', async ({ page }) => {
  await open(page, '/projects/4');
  await page.getByRole('link', { name: 'Deleted' }).click();
  await page.getByRole('heading', { name: 'Deleted' }).waitFor();
  await picture(page, '[step:Open Deleted]');
  await expect(page.getByText('The flow is deleted.')).toContainText(/Last declared .* by batch #8 .*; dropped .* by batch #9 /);
  await expect(page.locator('figure', { hasText: 'listing-2.png' })).toContainText(/Last drawn .* by batch #8 .*; dropped .* by batch #9 /);
});

test('[finding:deleted-flow-named] each flow that went, whole or in part, is named', async ({ page }) => {
  await open(page, '/projects/4/deleted');
  await expect(page.getByRole('heading', { name: /^(Join|Find a light)$/ })).toHaveText(['Join', 'Find a light']);
});
