import { expect, test } from '@playwright/test';
import { open, picture, reader } from './walk';

test.use(reader);

test('[finding:awaited-first] the project an agent waits on is first, and says so', async ({ page }) => {
  await open(page, '/');
  await picture(page, '[step:Open lightbox]');
  const first = page.getByRole('row').nth(1);
  await expect(first).toContainText('example.test/fixtures/compass');
  await expect(first).toContainText('An agent waits');
});

test("[finding:judged-in-place] a project's pictures are judged on its inbox, in one review", async ({ page }) => {
  await open(page, '/');
  await page.getByRole('link', { name: 'example.test/fixtures/compass' }).click();
  await page.locator('article.waiting').first().waitFor();
  await picture(page, "[step:Open a project's inbox]");
  for (const verdict of await page.locator('article.waiting select.verdict').all()) await verdict.selectOption('pass');
  await page.getByPlaceholder("The review's summary").fill('Both read well.');
  await page.getByRole('button', { name: 'Submit the review' }).click();
  await expect(page.locator('output.said')).toHaveText(/^Submitted: review #\d+, taken by the agent waiting for it\.$/);
  await page.reload();
  await expect(page.getByText('Nothing waits.', { exact: true })).toBeVisible();
});

test('[finding:nothing-waits] once every picture is judged, the first page says nothing waits', async ({ page }) => {
  await open(page, '/');
  const projects = page.locator('table a');
  while (await projects.count()) {
    await projects.first().click();
    await page.locator('article.waiting').first().waitFor();
    for (const verdict of await page.locator('article.waiting select.verdict').all()) await verdict.selectOption('pass');
    await page.getByRole('button', { name: 'Submit the review' }).click();
    await page.locator('output.said', { hasText: /^Submitted: / }).waitFor();
    await page.goto('/');
  }
  await picture(page, '[step:Nothing waits]');
  await expect(page.getByText('Nothing waits for you')).toBeVisible();
  await expect(page.getByRole('link', { name: 'every project' })).toBeVisible();
});
