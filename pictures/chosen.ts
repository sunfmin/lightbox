/**
 * The step chosen in the desk's strip, tested in the page picture run's
 * browser: its ring is seen whatever colour the picture in it is.
 *
 *     node pictures/chosen.ts [--binary target/debug/lightbox]
 *
 * It adds one picture of each colour in `COLOURS` to a store of its own, each a
 * step of one card, serves it, and on the desk, light and dark, chooses each in
 * turn and checks the pixels drawn left of, over and right of its picture:
 *
 * - a ring of the desk's ink goes round it, and what is on either side of the
 *   ring, the picture's side too, contrasts with it by `CONTRAST` or more;
 * - focused by the keyboard, it has the pencil's ring as well, and keeps its own.
 *
 * It prints one JSON object and exits 1 on the first check that fails. Like
 * pictures.ts it is not in `./gate.sh`: a browser is too slow for the fast gate.
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Page } from 'playwright';

import { assert, colour, run } from './annotate.ts';
import { APPEARANCES, type Fixture, isMain, loaded, withServed } from './pictures.ts';
import { decodePng, encodeSolidPng, parseColor, type Rgb } from './png.ts';

// The pictures: the darkest and the lightest, the ink of each appearance, a
// mid grey and the pencil's red.
const COLOURS = ['#000000', '#ffffff', '#1c2025', '#e7e9ec', '#808080', '#cf3426'];

// What WCAG asks of a mark that is no text, against what is beside it.
const CONTRAST = 3;

// How far out of the picture is looked at, in px: past every ring, and short
// of the next step's picture.
const OUT = 8;

function sameRgb(a: Rgb, b: Rgb): boolean {
  return a[0] === b[0] && a[1] === b[1] && a[2] === b[2];
}

function findRgb(bands: Rgb[], target: Rgb, start: number, end = bands.length): number {
  for (let i = start; i < end; i++) {
    if (sameRgb(bands[i], target)) return i;
  }
  return -1;
}

/** WCAG's contrast ratio of two colours, 1 to 21. */
function contrast(one: Rgb, other: Rgb): number {
  const luminance = (rgb: Rgb): number => {
    const [red, green, blue] = rgb.map((v) => {
      const c = v / 255;
      return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
  };
  const a = luminance(one);
  const b = luminance(other);
  const light = Math.max(a, b);
  const dark = Math.min(a, b);
  return (light + 0.05) / (dark + 0.05);
}

/**
 * The colours met going out from the chosen step's picture, its own first, each
 * once where it is many pixels wide, by the side gone out of.
 */
async function around(page: Page): Promise<Record<string, Rgb[]>> {
  const box = (await page.locator('.desk .run [aria-current] img').boundingBox())!;
  const shot = decodePng(await page.screenshot());
  const left = Math.round(box.x);
  const top = Math.round(box.y);
  const right = Math.round(box.x + box.width);
  const middle = Math.round(box.y + box.height / 2);
  const ways: Record<string, Array<[number, number]>> = {
    left: Array.from({ length: OUT + 2 }, (_, n) => [left + 1 - n, middle]),
    top: Array.from({ length: OUT + 2 }, (_, n) => [Math.floor((left + right) / 2), top + 1 - n]),
    right: Array.from({ length: OUT + 2 }, (_, n) => [right - 2 + n, middle]),
  };
  const result: Record<string, Rgb[]> = {};
  for (const [side, points] of Object.entries(ways)) {
    const bands: Rgb[] = [];
    for (const [x, y] of points) {
      const rgb = shot.pixel(x, y);
      if (bands.length === 0 || !sameRgb(bands[bands.length - 1], rgb)) {
        bands.push(rgb);
      }
    }
    result[side] = bands;
  }
  return result;
}

async function check(fixture: Fixture): Promise<string[]> {
  const repo = fixture.repo('colours', 'https://example.test/fixtures/colours');
  const shots = join(repo, 'shots');
  mkdirSync(shots, { recursive: true });
  for (let n = 0; n < COLOURS.length; n++) {
    writeFileSync(join(shots, `${n}.png`), encodeSolidPng(400, 300, COLOURS[n]));
  }
  fixture.run(['add', '--submitter', 'chosen test', shots], { cwd: repo });
  const [project] = [...fixture.projectIds().values()];
  const checked: string[] = [];

  await withServed(fixture, fixture.env, async (served) => {
    for (const appearance of APPEARANCES) {
      const page = await fixture.browser.newPage({
        viewport: { width: 1440, height: 900 },
        colorScheme: appearance,
      });
      try {
        await page.goto(`${served.url}/?project=${project}`);
        const steps = page.locator('.desk .run button');
        await steps.first().waitFor();
        const count = await steps.count();
        assert(count === COLOURS.length, `${count} steps of ${COLOURS.length} pictures`);
        const ink = parseColor(await colour(page, 'ink'));
        const pencil = parseColor(await colour(page, 'pencil'));

        for (let n = 0; n < COLOURS.length; n++) {
          const drawn = COLOURS[n];
          await steps.nth(n).click();
          await page.mouse.move(0, 0);
          await loaded(page);
          for (const [side, bands] of Object.entries(await around(page))) {
            const where = `${drawn} on the ${appearance} desk, ${side}: ${JSON.stringify(bands)}`;
            const at = findRgb(bands, ink, 1, bands.length - 1);
            assert(at !== -1, `no ring apart from the picture: ${where}`);
            const least = Math.min(contrast(ink, bands[at - 1]), contrast(ink, bands[at + 1]));
            assert(
              least >= CONTRAST,
              `the ring contrasts by ${least.toFixed(1)} with what is beside it: ${where}`,
            );
          }
          // Off it and back by the keyboard, so the browser shows focus.
          await page.locator('.desk .run [aria-current]').focus();
          await page.keyboard.press('Tab');
          await page.keyboard.press('Shift+Tab');
          for (const [side, bands] of Object.entries(await around(page))) {
            const hasInk = findRgb(bands, ink, 1) !== -1;
            const hasPencil = findRgb(bands, pencil, 1) !== -1;
            assert(
              hasInk && hasPencil,
              `focused, not both rings: ${drawn} on the ${appearance} desk, ${side}: ${JSON.stringify(bands)}`,
            );
          }
        }
        checked.push(`${COLOURS.length} colours on the ${appearance} desk`);
      } finally {
        await page.close();
      }
    }
  });
  return checked;
}

if (isMain(import.meta.url)) {
  await run('chosen', check);
}
