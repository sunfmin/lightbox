import { expect, test } from '@playwright/test';
import { open, picture, reader } from './walk';

test.use(reader);

test("[finding:steps-in-order] a flow's steps are in its order, each with its latest picture", async ({ page }) => {
  await open(page, '/projects');
  await page.getByRole('link', { name: 'example.test/fixtures/harbor' }).click();
  await page.getByRole('link', { name: 'Its flows' }).waitFor();
  await picture(page, '[step:Pick a project]');
  await page.getByRole('link', { name: 'Its flows' }).click();
  const steps = page.locator('ol.strip').first().locator('li.step');
  await steps.first().waitFor();
  await picture(page, '[step:Follow its flows]');
  await expect(steps.locator('b:not(.number)')).toHaveText(['Open', 'Signed in', 'Tides']);
  await expect(steps.locator('figcaption')).toContainText(['v1, from batch #5', 'v3, from batch #5', 'v2, from batch #5']);
});

test('[finding:gap-said] a step no render test pictures says so', async ({ page }) => {
  await open(page, '/projects/1/flows');
  await expect(page.locator('li.step', { hasText: 'Alert on' })).toContainText('No picture of this step yet');
});

test("[finding:note-on-next-version] a step's page shows the agent's note on the comment before it", async ({ page }) => {
  await open(page, '/projects/1/flows');
  await page.locator('li.step', { hasText: 'Signed in' }).locator('figure a').first().click();
  await page.locator('figure output', { hasText: 'pixels differ' }).waitFor();
  await picture(page, '[step:Open a step]');
  await expect(page.locator('ol.comments li', { hasText: 'The harbour name is clipped' })).toContainText(
    "Agent: Shortened to the harbour's own name",
  );
});
