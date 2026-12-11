import { expect, test, type Page } from '@playwright/test';
import { spawn } from 'node:child_process';
import { rmSync } from 'node:fs';
import { join } from 'node:path';
import { comment, desk, LIGHTBOX, open, panel, picture, reader, receipt, repository } from './walk';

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

type Waiting = { batch: number; url: string; ended: Promise<{ code: number | null; answer: any }> };

/** Starts `binary` with `args` in `cwd`, rejecting at once if it fails to start or exits before printing its waiting line on stderr. */
const startWaiting = async (binary: string, args: string[], cwd: string, env: NodeJS.ProcessEnv): Promise<Waiting> => {
  const command = spawn(binary, args, { cwd, env });
  let said = '';
  let answer = '';
  let started = false;
  let settled = false;
  let cleaned = false;
  const cleanup = () => {
    if (cleaned) return;
    cleaned = true;
    rmSync(cwd, { recursive: true, force: true });
  };
  command.stdout.on('data', (some) => (answer += some));
  let resolveEnded!: (value: { code: number | null; answer: any }) => void;
  let rejectEnded!: (reason?: unknown) => void;
  const ended = new Promise<{ code: number | null; answer: any }>((done, fail) => {
    resolveEnded = done;
    rejectEnded = fail;
  });
  await new Promise<void>((done, fail) => {
    const reject = (message: string) => {
      if (settled) return;
      settled = true;
      fail(new Error(message));
    };
    command.stderr.on('data', (some) => {
      said += some;
      if (!settled && said.includes('\n')) {
        settled = true;
        started = true;
        done();
      }
    });
    command.on('error', (error) => {
      cleanup();
      if (!started) {
        reject(`lightbox review failed to start (${error.message}); stdout: ${answer.trim() || '(empty)'}; stderr: ${said.trim() || '(empty)'}`);
      } else {
        rejectEnded(error);
      }
    });
    command.on('close', (code, signal) => {
      cleanup();
      if (!started) {
        reject(
          `lightbox review exited before waiting (code=${code}, signal=${signal}); stdout: ${answer.trim() || '(empty)'}; stderr: ${said.trim() || '(empty)'}`,
        );
      } else {
        try {
          resolveEnded({ code, answer: JSON.parse(answer) });
        } catch (error) {
          rejectEnded(new Error(`lightbox review exited with invalid JSON (code=${code}); stdout: ${answer}; stderr: ${said}: ${error}`));
        }
      }
    });
  });
  const firstLine = said.slice(0, said.indexOf('\n'));
  return { ...(JSON.parse(firstLine) as { batch: number; url: string }), ended };
};

/** A real `lightbox review` of one picture of a project of its own, waiting on the server at `url`. */
const waiting = async (page: Page, url: string) => {
  const { cwd, env } = repository('sextant', 'sextant-dial');
  await page.setContent('<h1>Sextant</h1><p>Hold it level.</p>');
  await page.screenshot({ path: join(cwd, 'dial.png') });
  const args = ['review', 'dial.png', '--submitter', 'sextant agent', '--server', url, '--timeout', '100s'];
  return startWaiting(LIGHTBOX, args, cwd, env);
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
  await picture(page, '[step:打开 lightbox]');
  await expect(page.locator('.switcher .which b')).toHaveText('pilot');
  await page.locator('.switcher + .awaited a', { hasText: 'An agent waits' }).click();
  await expect(asks(page)).toContainText('An agent waits: only what it asks about');
  await picture(page, '[step:打开 agent 在等的评审]');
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
  await picture(page, '[step:判定它问的每张画面]');
  await submit(page);
  await picture(page, '[step:提交它在等的评审]');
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
  const verdicts = await page.evaluate(() =>
    Object.keys(localStorage)
      .filter((key) => key.startsWith('lightbox-draft-'))
      .flatMap((key) => Object.values(JSON.parse(localStorage.getItem(key) ?? '{}').images).map((one: any) => one.verdict)),
  );
  expect(verdicts).toEqual([null]);
  await panel(page).locator('.record').getByRole('button', { name: 'Remove' }).click();
  await expect(panel(page)).toBeHidden();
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

test('[finding:waiting-fails-fast] waiting() rejects at once with diagnostics when lightbox review exits early or fails to start', async ({ baseURL }) => {
  const { cwd, env } = repository('sextant-early', 'sextant-early');
  let early = '';
  try {
    await startWaiting(LIGHTBOX, ['review', 'missing.png', '--submitter', 'sextant agent', '--server', baseURL!, '--timeout', '10s'], cwd, env);
  } catch (error) {
    early = (error as Error).message;
  }
  expect(early).toMatch(/code=\d+.*stdout:.*error.*stderr:/s);

  const missingRepo = repository('sextant-missing', 'sextant-missing');
  let missing = '';
  try {
    await startWaiting('/nonexistent/lightbox-binary', ['review'], missingRepo.cwd, missingRepo.env);
  } catch (error) {
    missing = (error as Error).message;
  }
  expect(missing).toMatch(/failed to start.*ENOENT.*stdout:.*stderr:/s);
});
