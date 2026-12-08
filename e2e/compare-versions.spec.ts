import { expect, test, type Page } from '@playwright/test';
import { at, desk, open, picture, reader, receipt } from './walk';

test.use(reader);
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(90_000);

// A picture of three versions, two comments on the second.
const THREE = `${at('harbor')}&card=flow%3ACheck+today%27s+tide&step=2`;
const version = (page: Page, seq: number) => page.locator('.versions button', { has: page.locator('b', { hasText: `v${seq}` }) });
const said = (page: Page) => page.locator('.about .remark');
const loaded = (page: Page, selector: string) =>
  page.waitForFunction((selector) => {
    const image = document.querySelector<HTMLImageElement>(selector);
    return image?.complete && image.naturalWidth > 0;
  }, selector);

test('[finding:compare-any] a picture is compared with any of its versions, held or side by side, until another is opened', async ({ page }) => {
  await open(page, THREE);
  await expect(page.locator('.versions li')).toHaveText([/^v3.*ago\s*Shown$/, /^v2.*ago\s*Compared with$/, /^v1.*ago$/]);
  await version(page, 1).click();
  await expect(version(page, 1)).toContainText('Compared with');
  await expect(version(page, 2)).not.toContainText('Compared with');
  await loaded(page, '.place .was');
  await expect(page.locator('.place .was')).toBeHidden();
  await page.keyboard.down('h');
  await expect(page.locator('.place .was')).toBeVisible();
  await expect(page.locator('.view [data-was]')).toHaveAttribute('data-was', 'Earlier version, v1');
  await page.keyboard.up('h');
  await expect(page.locator('.place .was')).toBeHidden();
  await page.keyboard.press('b');
  await expect(page.locator('.view figcaption')).toHaveText(['Earlier version, v1', 'This version, v3, en']);
  await loaded(page, '.view figure:first-child img');
  await picture(page, '[step:Compare with the first version]');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowLeft');
  await expect(version(page, 2)).toContainText('Compared with');
  await expect(page.locator('.view figcaption').first()).toHaveText('Baseline, v2');
});

test("[finding:read-what-was-said] an earlier comment is read beside the picture with its state and the agent's note, its place marked on its own version; a picture with neither says nothing", async ({ page }) => {
  await open(page, THREE);
  await expect(said(page)).toHaveCount(2);
  await expect(said(page).first()).toContainText('Too much space under the next tide');
  await expect(said(page).first()).toContainText('Unread on v2');
  const acted = said(page).last();
  await expect(acted).toContainText('The harbour name is clipped');
  await expect(acted).toContainText('Done on v2');
  await expect(acted.getByText("Shortened to the harbour's own name")).toBeVisible();
  await expect(page.locator('.view .mark')).toHaveCount(0);
  await page.keyboard.press('b');
  await expect(page.locator('.view figure').first().locator('.mark')).toHaveText(['2', '1']);
  await expect(page.locator('.view figure').last().locator('.mark')).toHaveCount(0);
  await loaded(page, '.view figure:first-child img');
  await picture(page, '[step:Read what you said of it]');
  const read = page.waitForResponse(/\/past$/);
  await page.keyboard.press('ArrowLeft');
  await read;
  await expect(page.locator('.about h2')).toHaveText('Open');
  await expect(page.locator('.about h3')).toHaveText(['Also drawn in']);
});

test('[finding:deliver-from-the-desk] a review not delivered says why on the desk, and delivered again from there says which issue it is', async ({ page }) => {
  await desk(page, 'ledger');
  const undelivered = page.locator('.list #reviews li');
  await expect(undelivered).toContainText('no checkout of `factorium checkout list` has the origin');
  await picture(page, '[step:A review not delivered]');
  await undelivered.getByRole('button', { name: 'Deliver again' }).click();
  await expect(receipt(page)).toContainText('Filed as an issue');
  await expect(undelivered).toHaveCount(0);
});
