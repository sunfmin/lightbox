import { expect, test, type Page } from '@playwright/test';
import { open, panel, picture, reader, receipt } from './walk';

test.use(reader);

const inbox = async (page: Page, project: string) => {
  await open(page, '/');
  await page.locator('.list h2').getByRole('link', { name: project, exact: true }).click();
  await page.locator('details.card').first().waitFor();
};
const tide = (page: Page) => page.locator('details.card', { hasText: "Check today's tide" });

/** Every picture of the inbox passed, the folded ones too, in one submit. */
const passAll = async (page: Page) => {
  await page.locator('details.card, details.card details').evaluateAll((all) => {
    for (const one of all) (one as HTMLDetailsElement).open = true;
  });
  for (const verdict of await page.locator('main select.verdict').all()) await verdict.selectOption('pass');
  await panel(page).locator('button.submit').click();
  await receipt(page).waitFor();
};

test('[finding:awaited-first] the project an agent waits on is first, and says so', async ({ page }) => {
  await open(page, '/');
  await picture(page, '[step:Open lightbox]');
  const first = page.locator('.list section.project').first();
  await expect(first.locator('h2')).toHaveText('compass');
  await expect(first).toContainText('An agent waits');
});

test('[finding:one-picture-a-card] an inbox shows one card per flow, one picture each', async ({ page }) => {
  await inbox(page, 'harbor');
  await picture(page, "[step:Open a project's inbox]");
  const cards = page.locator('details.card');
  await expect(cards.locator('b.name')).toHaveText(["Check today's tide", 'Set an alert', "(the repo's root)", 'docs/store']);
  await expect(cards.locator('img:visible')).toHaveCount(4);
});

test("[finding:states-under-their-step] a card opens on its steps, a screen's other states under their step", async ({ page }) => {
  await inbox(page, 'harbor');
  await tide(page).locator('b.name').click();
  await tide(page).locator('li.step', { hasText: 'Signed in' }).waitFor();
  await picture(page, '[step:Open a card]');
  await tide(page).getByText('1 other state').click();
  const others = tide(page).locator('.off:visible');
  await others.waitFor();
  await others.scrollIntoViewIfNeeded();
  await picture(page, "[step:Open a step's other states]");
  await expect(others).toContainText('Under step 3, Tides');
  await expect(others.locator('li.step')).toContainText('Empty');
});

test('[finding:looked-through-undone] one press passes a card, and Undo makes it wait again', async ({ page }) => {
  await inbox(page, 'harbor');
  await tide(page).getByRole('button', { name: 'Pass this flow' }).click();
  const undo = page.getByRole('button', { name: 'Undo' });
  await undo.waitFor();
  await picture(page, '[step:Press Pass this flow]');
  await expect(page.locator('.passed')).toContainText("Check today's tide: 4 states passed");
  await expect(tide(page)).toHaveCount(0);
  await undo.click();
  await expect(tide(page)).toHaveCount(1);
});

test("[finding:judged-in-place] a project's pictures are judged on its inbox, for the agent waiting", async ({ page }) => {
  await inbox(page, 'compass');
  await passAll(page);
  await expect(receipt(page)).toContainText('Taken by the agent that was waiting for this review');
  await page.reload();
  await expect(page.getByText('Nothing waits.', { exact: true })).toBeVisible();
});

test('[finding:nothing-waits] once every picture is judged, the first page says nothing waits', async ({ page }) => {
  await open(page, '/');
  const projects = page.locator('.list h2 a');
  while (await projects.count()) {
    await projects.first().click();
    await page.locator('details.card').first().waitFor();
    await passAll(page);
    await page.goto('/');
  }
  await picture(page, '[step:Nothing waits]');
  await expect(page.getByText('Nothing waits for you')).toBeVisible();
  await expect(page.getByRole('link', { name: 'every project' })).toBeVisible();
});
