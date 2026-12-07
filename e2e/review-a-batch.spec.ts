import { expect, test, type Page } from '@playwright/test';
import { comment, open, panel, picture, reader, receipt } from './walk';

test.use(reader);

const signedIn = (page: Page) => page.locator('li.step', { hasText: 'Signed in' }).locator('figure a').first();

test('[finding:unchanged-folded] a batch shows what it changed, the unchanged folded away', async ({ page }) => {
  await open(page, '/');
  await page.getByRole('link', { name: 'every project' }).click();
  await page.getByRole('heading', { name: 'Projects' }).waitFor();
  await picture(page, '[step:Open the projects]');
  await page.getByRole('link', { name: 'harbor', exact: true }).click();
  await page.getByRole('link', { name: '#2', exact: true }).waitFor();
  await picture(page, '[step:Pick a project]');
  await page.getByRole('link', { name: '#2', exact: true }).click();
  await page.getByRole('heading', { name: 'Batch #2', exact: true }).waitFor();
  await picture(page, '[step:Open a batch]');
  await expect(page.getByText('unchanged, folded away')).toBeVisible();
  await page.getByRole('link', { name: 'show them' }).click();
  await expect(page.getByRole('link', { name: 'Only the new and changed' })).toBeVisible();
});

test('[finding:review-filed] a comment and a verdict go in the review of the batch, filed as an issue', async ({ page }) => {
  await open(page, '/batches/2');
  await signedIn(page).click();
  await page.locator('figure output', { hasText: 'pixels differ' }).waitFor();
  await picture(page, '[step:Compare]');
  await comment(page, 'The title sits too high');
  await picture(page, '[step:Comment]');
  await page.locator('main .acts').getByRole('button', { name: 'Needs change' }).click();
  await page.getByRole('button', { name: 'Write a summary' }).click();
  await page.getByPlaceholder('What harbor should know of it all').fill('One more pass on the header.');
  await picture(page, '[step:Draft]');
  await panel(page).getByRole('button', { name: 'Send 1 comment' }).click();
  await receipt(page).waitFor();
  await picture(page, '[step:Submit]');
  await expect(receipt(page).getByRole('heading', { level: 3 })).toHaveText(/^harbor#\d+ Act on lightbox review \d+/);
  await expect(receipt(page)).toContainText('The title sits too high');
  await page.reload();
  await expect(page.locator('ol.comments')).toContainText('The title sits too high');
});

test("[finding:history-keeps-the-batch] a comment made by way of an image's history is in the batch's review", async ({ page }) => {
  await open(page, '/batches/2');
  await signedIn(page).click();
  await page.getByRole('link', { name: 'every version' }).click();
  const second = page.locator('figure', { hasText: 'v2 from batch' });
  await second.waitFor();
  await picture(page, "[step:Open an image's history]");
  await second.locator('a', { has: page.locator('img') }).click();
  await comment(page, 'The card could be one line');
  await page.goto('/batches/2');
  await panel(page).getByRole('button', { name: 'Send 1 comment' }).click();
  await expect(receipt(page).locator('article', { hasText: 'The card could be one line' })).toContainText('of batch #2');
});

test('[finding:an-issue-a-batch] comments on two batches, sent together, are an issue each', async ({ page }) => {
  for (const batch of ['1', '2']) {
    await open(page, `/batches/${batch}`);
    await signedIn(page).click();
    await comment(page, `Seen in batch ${batch}`);
  }
  await panel(page).getByRole('button', { name: 'Send 2 comments' }).click();
  await receipt(page).waitFor();
  await picture(page, '[step:Submit two batches]');
  await expect(receipt(page).getByRole('heading', { level: 3 })).toHaveText([/^harbor#\d+ /, /^harbor#\d+ /]);
});

test("[finding:receipt-answers] a batch's review opens again with each comment's state and the agent's note", async ({ page }) => {
  await open(page, '/batches/2');
  await page.locator('#reviews li', { hasText: 'The tides read well' }).getByRole('link', { name: 'What you submitted' }).click();
  await receipt(page).waitFor();
  await picture(page, '[step:See what came of it]');
  await expect(receipt(page).getByRole('listitem').filter({ hasText: 'The harbour name is clipped' })).toContainText(
    /Done\s*Agent: Shortened to the harbour's own name/,
  );
});
