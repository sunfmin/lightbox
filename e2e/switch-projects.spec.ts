import { expect, test, type Page } from '@playwright/test';
import { at, desk, open, picture, reader } from './walk';

test.use(reader);
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(90_000);

const named = (page: Page) => page.locator('.work .head h1');
const step = (page: Page) => page.locator('.work .about h2');
const which = (page: Page) => page.locator('.switcher .which');
const projects = (page: Page) => page.locator('#projects li:visible');
/** Opens the project `name` by keys alone. */
const turn = async (page: Page, name: string) => {
  await page.keyboard.press('g');
  await page.keyboard.type(name);
  await page.keyboard.press('Enter');
  await which(page).getByText(name, { exact: true }).waitFor();
  await named(page).waitFor();
};

test('[finding:switch-by-keys] by keys alone a project is found and opened, and turned back to it is at the step left, on reload and at / too', async ({ page }) => {
  await open(page, '/');
  await named(page).waitFor();
  await turn(page, 'harbor');
  await page.keyboard.press('ArrowRight');
  await expect(step(page)).toHaveText('Signed in');
  const left = page.url();
  await turn(page, 'lantern');
  await expect(page.locator('a.listed')).toHaveText([/Read the log/]);
  await turn(page, 'harbor');
  await picture(page, '[step:Turn back to where you were]');
  await expect(page).toHaveURL(left);
  await page.reload();
  await expect(step(page)).toHaveText('Signed in');
  await page.goto('/');
  await expect(page).toHaveURL(left);
});

test('[finding:switcher-lists-all] the switcher has every project, in the order of the groups of a list, each with its news in words; it finds by name, and Escape closes it', async ({ page }) => {
  await desk(page, 'harbor');
  await expect(which(page).getByRole('img', { name: 'Another project has something new' })).toBeVisible();
  await page.keyboard.press('g');
  await picture(page, '[step:Open the switcher]');
  await expect(projects(page)).toHaveText([
    /pilot\s*An agent waits · 1 text item · 1 acted on · 1 changed/,
    /compass\s*An agent waits$/,
    /harbor/,
    /almanac/,
    /beacon/,
    /lantern/,
    /ledger/,
  ]);
  await expect(page.locator('#projects [aria-current]')).toContainText('harbor');
  await page.keyboard.type('bea');
  await expect(projects(page)).toHaveText([/beacon/]);
  await page.keyboard.press('Escape');
  await expect(page.locator('#projects')).toBeHidden();
  await expect(which(page)).toContainText('harbor');
});

test('[finding:switcher-names-whole] on a phone, much news leaves a project its name, whole', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await open(page, at('harbor'));
  await which(page).click();
  const name = projects(page).filter({ hasText: 'An agent waits · 1 text item' }).locator('b');
  await expect(name).toBeVisible();
  expect(await name.evaluate((b) => b.scrollWidth - b.clientWidth)).toBe(0);
});

test('[finding:two-windows] two windows of one browser hold two projects, each on reload', async ({ page, context }) => {
  await desk(page, 'harbor');
  const other = await context.newPage();
  await desk(other, 'lantern');
  await page.reload();
  await other.reload();
  await expect(which(page)).toContainText('harbor');
  await expect(which(other)).toContainText('lantern');
});

test('[finding:nothing-new-opens] a project with nothing new is in the switcher, says so, and opens on its cards', async ({ page }) => {
  await desk(page, 'compass');
  await page.keyboard.press('g');
  await expect(projects(page).filter({ hasText: 'ledger' })).toContainText('Nothing new');
  await page.keyboard.press('Escape');
  await turn(page, 'ledger');
  await expect(page.locator('a.listed')).toHaveText([/screens/]);
});

test('[finding:opened-small] opened in a window with no size yet, as a tab behind others may be, the desk shows a card once it has one', async ({ page }) => {
  await page.setViewportSize({ width: 1, height: 1 });
  await open(page, '/?project=5');
  await which(page).waitFor({ state: 'attached' });
  await page.setViewportSize(reader.viewport);
  await expect(named(page)).toHaveText('Read the log');
});
