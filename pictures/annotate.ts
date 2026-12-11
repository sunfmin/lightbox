/**
 * Drawing and commenting on the desk, tested in the page picture run's browser:
 * a box dragged across a 1206x2622 picture, released outside it, its comment
 * written in the page's own box.
 *
 *     node pictures/annotate.ts [--binary target/debug/lightbox]
 *
 * It adds two versions of one tall picture to a store of its own, serves it,
 * and on the desk, in a 1920 px window, checks:
 *
 * - the picture is shown in its own shape, taller than the 720 px it was once
 *   capped at;
 * - a drag draws a live box in the pencil while it moves, and releasing it
 *   outside the picture still ends it;
 * - the comment box opens focused beside it, and typing and Enter keep a region
 *   comment of the right geometry in the image's own pixels;
 * - a click opens the box for a point, and Escape discards it;
 * - the browser's `prompt` is never called (it is stubbed to fail the test).
 *
 * It prints one JSON object and exits 1 on the first check that fails. Like
 * pictures.ts it is not in `./gate.sh`: a browser is too slow for the fast gate.
 */
import { existsSync, mkdtempSync, realpathSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import type { Page } from 'playwright';

import { fail, Fixture, isMain, loadPlaywright, withServed } from './pictures.ts';

const WIDTH = 1206;
const HEIGHT = 2622;

export class CheckFailure extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'CheckFailure';
  }
}

export function assert(condition: unknown, message: string): asserts condition {
  if (!condition) {
    throw new CheckFailure(message);
  }
}

/**
 * The browser test `name`: runs `check` on a fixture of its own, printing what
 * it checked as one JSON object and exiting 1 on the first check that fails.
 */
export async function run(name: string, checkFn: (fixture: Fixture) => Promise<string[]>): Promise<void> {
  const { values } = parseArgs({
    options: {
      binary: { type: 'string', default: 'target/debug/lightbox' },
    },
  });
  const binary = resolve(values.binary!);
  if (!existsSync(binary) || !statSync(binary).isFile()) {
    fail(`${name}: no binary at ${binary}: cargo build -p lightbox --features local,serve,remote`);
  }
  const scratch = realpathSync(mkdtempSync(join(tmpdir(), `lightbox-${name}-`)));
  const { chromium } = await loadPlaywright();
  try {
    const browser = await chromium.launch();
    try {
      const checked = await checkFn(new Fixture(scratch, binary, browser));
      process.stdout.write(`${JSON.stringify({ ok: true, checked })}\n`);
    } finally {
      await browser.close();
    }
  } catch (error) {
    if (error instanceof CheckFailure) {
      process.stdout.write(`${JSON.stringify({ ok: false, failed: error.message })}\n`);
      process.exit(1);
    }
    throw error;
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
}

/**
 * Two versions of one tall picture added, each in a batch of its own: the
 * image, its project and the two batches.
 */
export async function tall(fixture: Fixture, submitter: string): Promise<[number, number, [number, number]]> {
  const repo = fixture.repo('tall', 'https://example.test/fixtures/tall');
  const picture = join(repo, 'screens', 'tides.png');
  const batches: number[] = [];
  for (const round of [1, 2]) {
    await fixture.screen(picture, 'tides', 'list', 'en', 'light', round);
    batches.push(fixture.run(['add', '--submitter', submitter, join(repo, 'screens')], { cwd: repo }).batch);
  }
  const [image] = [...fixture.images().values()];
  const [project] = [...fixture.projectIds().values()];
  return [image, project, [batches[0], batches[1]]];
}

/** The colour token `--<token>` as the browser computes it on the page. */
export async function colour(page: Page, token: string): Promise<string> {
  return page.evaluate((t: string) => {
    const probe = document.body.appendChild(document.createElement('i'));
    probe.style.color = `var(--${t})`;
    const { color } = getComputedStyle(probe);
    probe.remove();
    return color;
  }, token);
}

async function check(fixture: Fixture): Promise<string[]> {
  const [image, project] = await tall(fixture, 'annotate test');
  const draft = `lightbox-draft-${project}`;
  const checked: string[] = [];

  await withServed(fixture, fixture.env, async (served) => {
    const context = await fixture.browser.newContext({ viewport: { width: 1920, height: 1140 } });
    await context.addInitScript("window.prompt = () => { window.prompted = true; throw new Error('prompt'); };");
    try {
      const page = await context.newPage();
      await page.goto(`${served.url}/?project=${project}`);
      await page.waitForSelector('.annotate img');
      await page.waitForFunction('[...document.images].every((image) => image.complete && image.naturalWidth)');
      const shown = page.locator('.annotate img');
      const box = (await shown.boundingBox())!;
      assert(box.height > 720, `the picture is shown ${box.height} px tall`);
      assert(Math.abs(box.height / box.width - HEIGHT / WIDTH) < 0.01, `the picture is out of shape: ${JSON.stringify(box)}`);
      checked.push(`shown ${Math.round(box.width)}×${Math.round(box.height)}`);

      const at = (x: number, y: number): [number, number] => {
        const column = Math.min(Math.max(Math.trunc(((x - box.x) / box.width) * WIDTH), 0), WIDTH - 1);
        const row = Math.min(Math.max(Math.trunc(((y - box.y) / box.height) * HEIGHT), 0), HEIGHT - 1);
        return [column, row];
      };

      const start: [number, number] = [box.x + box.width * 0.2, box.y + box.height * 0.3];
      const middle: [number, number] = [box.x + box.width * 0.5, box.y + box.height * 0.4];
      const end: [number, number] = [box.x + box.width + 120, box.y + box.height * 0.55];

      await page.mouse.move(start[0], start[1]);
      await page.mouse.down();
      await page.mouse.move(middle[0], middle[1], { steps: 6 });
      const live = page.locator('.mark.live.region');
      assert((await live.count()) === 1, 'no box is drawn while dragging');
      const drawn = (await live.boundingBox())!;
      assert(drawn.width > 50 && drawn.height > 50, `the box drawn is ${JSON.stringify(drawn)}`);
      const border = await page.evaluate(() => getComputedStyle(document.querySelector('.mark.live')!).borderTopColor);
      const pencil = await colour(page, 'pencil');
      assert(border === pencil, `the box is drawn in ${border}, not the pencil ${pencil}`);
      checked.push(`a box ${Math.round(drawn.width)}×${Math.round(drawn.height)} drawn while dragging, in the pencil`);

      await page.mouse.move(end[0], end[1], { steps: 6 });
      await page.mouse.up();
      const [x0, y0] = at(start[0], start[1]);
      const [x1, y1] = at(end[0], end[1]);
      const expected = {
        shape: 'region',
        x: Math.min(x0, x1),
        y: Math.min(y0, y1),
        width: Math.abs(x1 - x0) + 1,
        height: Math.abs(y1 - y0) + 1,
      };
      assert(x1 === WIDTH - 1, 'the release was not outside the picture');
      assert(
        await page.evaluate(() => document.activeElement?.matches('.composer textarea') ?? false),
        'the comment box is not focused',
      );
      await page.keyboard.type('The tide times are too small');
      await page.keyboard.press('Enter');
      const comments = await page.evaluate(
        ([draftKey, imageKey]) => JSON.parse(localStorage.getItem(draftKey)!).images[imageKey].comments,
        [draft, `${image}:2`] as const,
      );
      assert(
        JSON.stringify(comments) === JSON.stringify([{ geometry: expected, text: 'The tide times are too small' }]),
        `kept ${JSON.stringify(comments)}, expected ${JSON.stringify(expected)}`,
      );
      assert((await page.locator('.composer').count()) === 0, 'the comment box stayed open after Enter');
      assert((await page.locator('.mark.drafted.region').count()) === 1, 'the saved comment has no mark');
      checked.push(`released outside, kept ${JSON.stringify(expected)}`);

      const point: [number, number] = [box.x + box.width * 0.6, box.y + box.height * 0.2];
      await page.mouse.click(point[0], point[1]);
      assert((await page.locator('.mark.live.point').count()) === 1, 'a click marks no point');
      assert(
        await page.evaluate(() => document.activeElement?.matches('.composer textarea') ?? false),
        'no comment box for the point',
      );
      await page.keyboard.press('Escape');
      assert((await page.locator('.composer, .mark.live').count()) === 0, 'Escape left the comment box');
      const kept = await page.evaluate(
        ([draftKey, imageKey]) => JSON.parse(localStorage.getItem(draftKey)!).images[imageKey].comments.length,
        [draft, `${image}:2`] as const,
      );
      assert(kept === 1, `Escape kept a comment: ${kept}`);
      checked.push("a click opens a point's box; Escape discards it");

      assert(!(await page.evaluate(() => (window as any).prompted === true)), "the browser's prompt was called");
      checked.push('prompt never called');
    } finally {
      await context.close();
    }
  });
  return checked;
}

if (isMain(import.meta.url)) {
  await run('annotate', check);
}
