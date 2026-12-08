import { expect, test, type Page } from '@playwright/test';
import { at, comment, open, panel, picture, reader, receipt } from './walk';

test.use(reader);

/** A comment left unsent on a step of the harbor project's flows. */
const leave = async (page: Page, text: string) => {
  await open(page, '/projects/1/flows');
  await page.locator('li.step', { hasText: 'Signed in' }).locator('figure a').first().click();
  await comment(page, text);
};
const column = (page: Page) => page.getByRole('complementary', { name: 'Your review' });
/** The harbor project's draft in the desk's review column. */
const unsent = (page: Page) => column(page).locator('section.drafted', { hasText: 'harbor' });

test('[finding:draft-found-again] the first page gathers what is not sent, and leads to where it is', async ({ page }) => {
  await leave(page, 'Name the harbour in full');
  await page.goto(at('harbor'));
  await unsent(page).waitFor();
  await picture(page, '[step:Open lightbox]');
  await expect(unsent(page)).toContainText('Name the harbour in full');
  await unsent(page).locator('.record .go').first().click();
  await expect(page.locator('.work .about h2')).toHaveText('Signed in');
  await picture(page, '[step:Go back to its picture]');
  await expect(page.locator('.work .mark.drafted')).toHaveCount(1);
});

test('[finding:draft-sent-once] sent from the desk, the draft is no longer counted', async ({ page }) => {
  await leave(page, 'Say which tide is next');
  await page.goto(at('harbor'));
  await column(page).getByRole('button', { name: /^Send/ }).click();
  await expect(receipt(page)).toContainText('Say which tide is next');
  await page.goto(at('harbor'));
  await page.locator('.work .head h1').waitFor();
  await expect(unsent(page)).toHaveCount(0);
});

test('[finding:fold-keeps-the-count] the review folded still shows how much is not sent', async ({ page }) => {
  await leave(page, 'Larger times');
  await panel(page).getByRole('button', { name: 'Fold the review' }).click();
  await panel(page).locator('.record').waitFor({ state: 'hidden' });
  await picture(page, '[step:Fold the review]');
  await expect(panel(page).locator('button.unsent')).toContainText('1');
});

test('[finding:sheet-opens] on a phone, the bar at the foot opens the review', async ({ page }) => {
  await leave(page, 'Larger times');
  await page.setViewportSize({ width: 390, height: 844 });
  await panel(page).locator('.record').waitFor({ state: 'hidden' });
  await panel(page).locator('button.unsent').click();
  await picture(page, '[step:Open the sheet]');
  await expect(panel(page).locator('.record')).toBeVisible();
});
