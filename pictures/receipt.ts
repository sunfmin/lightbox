/**
 * A submitted review's receipt, tested in the page picture run's browser: the
 * overlay that shows, after a submit, the issue filed and everything the agent
 * will read.
 *
 *     node pictures/receipt.ts [--binary target/debug/lightbox]
 *
 * It adds two versions of one tall picture to a store of its own, whose issues
 * a stand-in `factorium` files, and checks:
 *
 * - two comments and a summary submitted open the overlay with the issue's id
 *   and title as they were filed, both comments' words and crops, the summary
 *   and, folded, the issue's body; every comment is still unread;
 * - Escape, the button and a click outside each close it, the page not
 *   reloaded and the picture where it was scrolled; a text selection let go
 *   outside does not;
 * - what is sent while that issue is open joins it: a submit spanning two
 *   batches shows it twice, and files none; when one of the two is refused,
 *   which was sent and which was not, the unsent still in the column;
 * - an undelivered review shows its reason, opens again from the desk's list,
 *   and is delivered again from there;
 * - one a `lightbox review` waits on says the agent has it.
 *
 * It prints one JSON object and exits 1 on the first check that fails. Like
 * pictures.ts it is not in `./gate.sh`: a browser is too slow for the fast gate.
 */
import { readdirSync, readFileSync, unlinkSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Route } from 'playwright';

import { assert, colour, run, tall } from './annotate.ts';
import { SCROLLED } from './panel.ts';
import { type Fixture, isMain, loaded, receipt, submit, summarize, withServed } from './pictures.ts';

const OVERLAY = 'dialog.receipts';

async function check(fixture: Fixture): Promise<string[]> {
  const [_image, project, [first, second]] = await tall(fixture, 'receipt test');
  fixture.tracker([{ name: 'tall', path: join(fixture.scratch, 'tall'), base: 'main' }]);
  const failing = join(fixture.scratch, 'fail');
  const checked: string[] = [];

  const table = (name: string): any[] => fixture.run(['db', 'export']).tables[name];

  await withServed(fixture, fixture.env, async (served) => {
    const context = await fixture.browser.newContext({ viewport: { width: 1440, height: 640 } });
    try {
      const page = await context.newPage();
      const overlay = page.locator(OVERLAY);

      const load = async (path: string): Promise<void> => {
        await page.goto(`${served.url}${path}`);
        await loaded(page);
        await page.evaluate(() => {
          (window as any).stayed = true;
        });
      };

      const comment = async (text: string, down: number, across = 0): Promise<void> => {
        const box = (await page.locator('.annotate img').boundingBox())!;
        const view = (await page.locator('.work .stage').boundingBox())!;
        const x = box.x + box.width * 0.2;
        const y = view.y + view.height * down;
        await page.mouse.move(x, y);
        await page.mouse.down();
        if (across) {
          await page.mouse.move(x + box.width * across, y + 40, { steps: 4 });
        }
        await page.mouse.up();
        await page.keyboard.type(text);
        await page.keyboard.press('Enter');
      };

      const send = async (summary: string): Promise<void> => {
        if (summary) {
          await summarize(page, summary);
        }
        await submit(page);
      };

      const closed = async (how: string, scrolled: number): Promise<void> => {
        assert(!(await overlay.isVisible()), `${how} does not close the overlay`);
        const now = (await page.evaluate(SCROLLED)) as number;
        assert(now === scrolled, `${how} moved the picture to ${now}, not ${scrolled}`);
        assert(await page.evaluate(() => (window as any).stayed === true), `${how} reloaded the page`);
      };

      // Two comments and a summary, submitted with the picture scrolled down.
      await load(`/?batch=${second}`);
      await page.evaluate(() => {
        document.querySelector('.work .stage')!.scrollTop = 120;
      });
      await comment('The tide times are too small', 0.2, 0.5);
      await comment('Is this <low> water?', 0.5);
      assert(((await page.evaluate(SCROLLED)) as number) > 0, 'the picture is not scrolled');
      await send('Larger times, please.');

      const filedFiles = readdirSync(fixture.filed);
      assert(filedFiles.length === 1, `expected 1 filed issue, found ${filedFiles.length}`);
      const filedName = filedFiles[0];
      const filedContent = readFileSync(join(fixture.filed, filedName), 'utf8');
      const nl = filedContent.indexOf('\n');
      const title = filedContent.slice(0, nl);
      const body = filedContent.slice(nl + 1);

      let said = await overlay.innerText();
      for (const part of [
        `tall#${filedName}`,
        title,
        'The tide times are too small',
        'Is this <low> water?',
        'Larger times, please.',
        'tides.png v2',
        'screens/tides.png',
      ]) {
        assert(said.includes(part), `the overlay lacks ${JSON.stringify(part)}: ${said}`);
      }
      await loaded(page);
      const crops = await page.evaluate((sel: string) => {
        const inside = (outer: DOMRect, inner: DOMRect) =>
          inner.left >= outer.left - 9 &&
          inner.right <= outer.right + 9 &&
          inner.top >= outer.top - 9 &&
          inner.bottom <= outer.bottom + 9;
        return [...document.querySelectorAll(`${sel} .record .crop`)].map((crop) => {
          const mark = crop.querySelector('.crop-mark')!;
          const img = crop.querySelector('img') as HTMLImageElement;
          return (
            img.naturalWidth > 0 &&
            inside(crop.getBoundingClientRect(), mark.getBoundingClientRect()) &&
            mark.classList[1]
          );
        });
      }, OVERLAY);
      assert(
        JSON.stringify(crops) === JSON.stringify(['region', 'point']),
        `the crops, each with its mark: ${JSON.stringify(crops)}`,
      );
      assert(!(await overlay.locator('.filed').isVisible()), "the issue's body is not folded");
      await overlay.locator('details > summary').click();
      assert(
        (await overlay.locator('.filed').innerText()).trim() === body.trim(),
        'the body is not the one filed',
      );
      const states = table('comments').map((row: any) => row.state);
      assert(
        JSON.stringify(states) === JSON.stringify(['unread', 'unread']),
        `the receipt marked the comments ${JSON.stringify(states)}`,
      );
      checked.push(
        `two comments and a summary: tall#${filedName} with its title, both crops, the body folded, both unread`,
      );

      // Closed three ways, sent anew each time; the column gone, the picture
      // has another width, so what is kept is where it is while this is open.
      let scrolled = (await page.evaluate(SCROLLED)) as number;
      const words = (await overlay.locator('.record .words').first().boundingBox())!;
      await page.mouse.move(words.x + 2, words.y + 5);
      await page.mouse.down();
      await page.mouse.move(5, 300, { steps: 4 });
      await page.mouse.up();
      assert(await overlay.isVisible(), 'a selection let go outside closes the overlay');
      await page.mouse.click(5, 300);
      await closed('a click outside', scrolled);

      const closeWays: Array<[string, () => Promise<void>]> = [
        ['Escape', () => page.keyboard.press('Escape')],
        ['its button', () => overlay.getByRole('button', { name: 'Close' }).click()],
      ];
      for (const [how, closeFn] of closeWays) {
        await comment(`Closed by ${how}`, 0.7);
        await send('');
        scrolled = (await page.evaluate(SCROLLED)) as number;
        await closeFn();
        await closed(how, scrolled);
      }
      checked.push('closed three ways, the page kept');

      // One submit of two batches: both join the issue open.
      const two = async (summary: string): Promise<void> => {
        const pairs: Array<[number, string]> = [
          [first, 'On the first'],
          [second, 'On the second'],
        ];
        for (const [batch, text] of pairs) {
          await load(`/?batch=${batch}`);
          await comment(text, 0.3);
        }
        await send(summary);
      };

      await two('Both, please.');
      said = await overlay.innerText();
      for (const part of ['On the first', 'On the second']) {
        assert(said.includes(part), `the overlay of two batches lacks ${JSON.stringify(part)}: ${said}`);
      }
      const joined = await overlay.locator('article.delivered h3').allInnerTexts();
      assert(
        JSON.stringify(joined) === JSON.stringify(['tall#41 being worked on', 'tall#41 being worked on']),
        `the overlay of two batches says ${JSON.stringify(joined)}`,
      );
      checked.push('a submit of two batches joins both to tall#41');

      // The first of two refused: the other is sent, and it stays.
      const refuse = async (route: Route): Promise<void> => {
        if (route.request().postDataJSON()?.review?.batch === first) {
          await route.fulfill({
            status: 500,
            contentType: 'application/json',
            body: '{"error": "the store is locked"}',
          });
        } else {
          await route.continue();
        }
      };

      await page.route('**/api/submit', refuse);
      await two('Once more.');
      const unsent = await overlay.locator('article.unsent').innerText();
      assert(
        unsent.includes('Not sent') && unsent.includes(`batch #${first}`) && unsent.includes('the store is locked'),
        unsent,
      );
      assert(
        (await overlay.locator('article.delivered').innerText()).includes('tall#41'),
        await overlay.innerText(),
      );
      await page.keyboard.press('Escape');
      const left = await page.locator('aside#review .record .words').allInnerTexts();
      assert(JSON.stringify(left) === JSON.stringify(['On the first']), `the column keeps ${JSON.stringify(left)}`);
      assert(
        (await page.locator('aside#review textarea[name=summary]').inputValue()) === 'Once more.',
        'the summary left with it',
      );
      await page.unroute('**/api/submit');
      checked.push('one of two refused: the overlay says which, and it stays in the column with the summary');

      // The tracker down: why, and delivered again from the overlay.
      writeFileSync(failing, '');
      await send('Once more.');
      said = await overlay.locator('article.undelivered').innerText();
      assert(said.startsWith('Not delivered') && said.includes('the daemon is not running'), said);
      const saidIn = await page.evaluate(
        (sel: string) => getComputedStyle(document.querySelector(`${sel} .undelivered.badge`)!).color,
        OVERLAY,
      );
      const amber = await colour(page, 'caution');
      assert(saidIn === amber, `said in ${saidIn}, not the amber ${amber}`);
      await page.keyboard.press('Escape');
      await load(`/?project=${project}`);
      await receipt(page);
      const again = overlay.locator('button.deliver');
      await again.click();
      await page.waitForFunction(
        (sel: string) => document.querySelector(`${sel} output.delivering`)?.textContent === 'Still not delivered.',
        OVERLAY,
      );
      unlinkSync(failing);
      await again.click();
      await page.waitForSelector(`${OVERLAY} article.delivered`);
      assert((await overlay.innerText()).includes('tall#41 being worked on'), await overlay.innerText());
      await page.keyboard.press('Escape');
      // The list is read anew beside the receipt, and may come after it: one
      // that still offers to deliver it times out here.
      await page.waitForSelector('#reviews button.deliver', { state: 'detached' });
      assert(await page.evaluate(() => (window as any).stayed === true), 'delivering again reloaded the page');
      checked.push('undelivered: the reason in the amber, opened again from the list and delivered to tall#41');

      // A batch an agent waits on: it has the review, no issue.
      fixture.awaitReview(second);
      await load(`/?batch=${second}`);
      await comment('For the one waiting', 0.3);
      await send('');
      said = await overlay.innerText();
      assert(said.includes('The agent has it') && !said.includes('tall#'), said);
      assert(readdirSync(fixture.filed).length === 1, 'another issue was filed');
      const commented = readFileSync(join(fixture.scratch, 'commented'), 'utf8').trim().split(/\s+/).filter(Boolean);
      assert(
        JSON.stringify(commented) === JSON.stringify(['41', '41', '41', '41', '41', '41']),
        `the comments made: ${JSON.stringify(commented)}`,
      );
      checked.push('a review an agent waits on says the agent has it');
    } finally {
      await context.close();
    }
  });
  return checked;
}

if (isMain(import.meta.url)) {
  await run('receipt', check);
}
