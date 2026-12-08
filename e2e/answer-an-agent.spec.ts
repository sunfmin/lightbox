import { expect, test, type Page } from '@playwright/test';
import { execFileSync, spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { comment, desk, open, panel, picture, reader, receipt } from './walk';

test.use(reader);
// A fresh store scales each picture down the first time a page asks for it.
test.setTimeout(120_000);

const asks = (page: Page) => page.locator('.work .asks');
const rows = (page: Page) => page.locator('.list a.listed .name');
const about = (page: Page) => page.locator('.work .about');
const submit = async (page: Page) => {
  await asks(page).getByRole('button', { name: 'Submit review' }).click();
  await receipt(page).waitFor();
};

/** A real `lightbox review` of one picture of a project of its own, waiting on the server at `url`. */
const waiting = async (page: Page, url: string) => {
  const repo = mkdtempSync(join(tmpdir(), 'lightbox-review-'));
  // No Orca on its path: it opens no tab of the person's.
  const env = { PATH: '/usr/bin:/bin', HOME: repo };
  const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=a', '-c', 'user.email=a@example.test', ...args], { cwd: repo, env });
  git('init', '-q', '-b', 'sextant-dial');
  git('remote', 'add', 'origin', 'https://example.test/fixtures/sextant');
  git('commit', '-q', '--allow-empty', '-m', 'first');
  await page.setContent('<h1>Sextant</h1><p>Hold it level.</p>');
  await page.screenshot({ path: join(repo, 'dial.png') });
  const args = ['review', 'dial.png', '--submitter', 'sextant agent', '--server', url, '--timeout', '100s'];
  const command = spawn(resolve(__dirname, '../target/debug/lightbox'), args, { cwd: repo, env });
  let said = '';
  let answer = '';
  command.stdout.on('data', (some) => (answer += some));
  const ended = new Promise<{ code: number | null; answer: any }>((done) =>
    command.on('close', (code) => {
      rmSync(repo, { recursive: true, force: true });
      done({ code, answer: JSON.parse(answer) });
    }),
  );
  await new Promise<void>((done) =>
    command.stderr.on('data', (some) => {
      said += some;
      if (said.includes('\n')) done();
    }),
  );
  return { ...(JSON.parse(said) as { batch: number; url: string }), ended };
};

test('[finding:review-ends] a review an agent waits on is opened from the list, commented on and submitted there, and the command ends with the comment', async ({ page, baseURL }) => {
  const review = await waiting(page, baseURL!);
  expect(review.url).toBe(`${baseURL}/?batch=${review.batch}`);
  await open(page, '/');
  await page.locator('.work .head h1').waitFor();
  await page.locator('.switcher .which').click();
  await page.locator('#projects a', { hasText: 'sextant' }).click();
  await page.locator('.list .awaited a').click();
  await expect(page).toHaveURL(new RegExp(`/\\?batch=${review.batch}&card=`));
  await expect(asks(page)).toContainText('An agent waits');
  await expect(asks(page)).toContainText('sextant agent on sextant-dial');
  await comment(page, 'Say which way is level');
  await submit(page);
  await expect(receipt(page)).toContainText('Taken by the agent that was waiting for this review');
  const { code, answer } = await review.ended;
  expect(code).toBe(0);
  expect(answer.feedback.map(({ text, path }: { text: string; path: string }) => [path, text])).toEqual([['dial.png', 'Say which way is level']]);
  await page.keyboard.press('Escape');
  await expect(asks(page)).not.toContainText('An agent waits');
  await expect(asks(page).getByRole('button', { name: 'Submit review' })).toHaveCount(0);
});

test('[finding:awaited-first] lightbox opens the project an agent waits on, the review it waits for at the top, which leads to its batch', async ({ page }) => {
  await open(page, '/');
  await page.locator('.work .head h1').waitFor();
  await picture(page, '[step:Open lightbox]');
  await expect(page.locator('.switcher .which b')).toHaveText('pilot');
  await page.locator('.switcher + .awaited a', { hasText: 'An agent waits' }).click();
  await expect(asks(page)).toContainText('An agent waits: only what it asks about');
  await picture(page, '[step:Open what an agent waits on]');
});

test('[finding:batch-alone] the list holds the pictures the batch changed, the unchanged asked for, and the whole project is one press away', async ({ page }) => {
  await desk(page, 'harbor');
  const whole = await rows(page).allTextContents();
  await open(page, '/?batch=2');
  await expect(page.locator('.switcher .which b')).toHaveText('harbor');
  await expect(asks(page)).toContainText('Batch #2: only what it changed');
  await expect(page.locator('.list .group.gone, .list details.judged, .list a.listed[href*="card=texts"]')).toHaveCount(0);
  const few = await rows(page).count();
  await page.getByRole('link', { name: 'Show them' }).click();
  await expect(page.getByRole('link', { name: 'Only what it changed' })).toBeVisible();
  expect(await rows(page).count()).toBeGreaterThan(few);
  await asks(page).getByRole('link', { name: 'Whole project' }).click();
  await expect(asks(page)).toHaveCount(0);
  expect(await rows(page).allTextContents()).toEqual(whole);
});

test('[finding:awaited-judged] each picture of the batch an agent waits on takes a verdict, and submitted, the agent has it', async ({ page }) => {
  await open(page, '/?batch=13');
  await about(page).getByRole('button', { name: 'Pass', exact: true }).click();
  await expect(panel(page).locator('.record')).toContainText('Pass');
  await picture(page, '[step:Judge each picture it asks about]');
  await submit(page);
  await picture(page, '[step:Submit the review it waits on]');
  await expect(receipt(page)).toContainText('Taken by the agent that was waiting for this review');
  await page.keyboard.press('Escape');
  await expect(about(page).getByRole('button', { name: 'Pass', exact: true })).toHaveCount(0);
});

test('[finding:only-its-batch] submitting an agent\'s review leaves what is written of the rest of the project', async ({ page }) => {
  await open(page, '/?batch=6&all=1');
  await comment(page, 'Of an older batch');
  await open(page, '/?batch=7');
  await asks(page).getByRole('button', { name: 'Submit review' }).click();
  // Nothing is written of it yet: its summary is.
  await panel(page).locator('textarea[name=summary]').fill('It reads well.');
  await submit(page);
  await expect(receipt(page)).toContainText('It reads well.');
  await page.keyboard.press('Escape');
  await expect(panel(page).locator('.record')).toHaveCount(1);
  await expect(panel(page)).toContainText('Of an older batch');
});

test('[finding:no-verdict-unasked] a batch no agent waits on takes comments and no verdict', async ({ page }) => {
  await open(page, '/?batch=2');
  await expect(asks(page).getByRole('button', { name: 'Submit review' })).toHaveCount(0);
  await expect(about(page).locator('.verdicts')).toHaveCount(0);
  await comment(page, 'The title sits too high');
});

test('[finding:batch-keeps-no-place] a batch looked through leaves the project where the person left it', async ({ page }) => {
  await desk(page, 'harbor');
  await page.locator('a.listed', { hasText: 'Set an alert' }).click();
  const left = page.url();
  await open(page, '/?batch=2');
  await asks(page).getByRole('link', { name: 'Whole project' }).click();
  await expect(page).toHaveURL(left);
});

test('[finding:awaited-line-leaves] once the review an agent waits on is sent, the desk no longer says one waits', async ({ page }) => {
  await desk(page, 'compass');
  await comment(page, 'Say which harbour');
  await panel(page).getByRole('button', { name: /^Send/ }).click();
  await receipt(page).waitFor();
  await expect(receipt(page)).toContainText('Taken by the agent that was waiting for this review');
  await expect(page.locator('.list .awaited')).toHaveCount(0);
});
