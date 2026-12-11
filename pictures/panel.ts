/**
 * The review column, tested in the page picture run's browser: a comment saved
 * on a tall picture lands in the column in view, one draft per project whether
 * the whole of it or one batch is open, and no browser dialog.
 *
 *     node pictures/panel.ts [--binary target/debug/lightbox]
 *
 * It adds two versions of one tall picture to a store of its own, serves it,
 * and checks, in a window 1440 px wide and 700 tall unless it says:
 *
 * - on the desk at the project there is no column until a box drawn and its
 *   comment saved appears as a record in it in view, no scroll, marked in the
 *   pencil, the button that sends it in view and counting it;
 * - the same record shows with the batch that made the version open alone; back
 *   at the project, a record is edited in place, and removing one removes its
 *   mark;
 * - submitted from the batch, it is one review of that batch, and the column goes;
 * - the review an agent waits on is sent with a summary and nothing else, and a
 *   summary left empty takes the column with it;
 * - at 390 px the column is a bar at the window's foot, its button in view, its
 *   count opening it as a sheet;
 * - no `prompt`, `confirm`, `alert` or `beforeunload` is ever used.
 *
 * It prints one JSON object and exits 1 on the first check that fails. Like
 * pictures.ts it is not in `./gate.sh`: a browser is too slow for the fast gate.
 */
import type { Page } from 'playwright';

import { assert, colour, run, tall } from './annotate.ts';
import { drag, type Fixture, isMain, submit as submitDraft, summarize, withServed } from './pictures.ts';

// Every dialog a page could open, and leaving's, each recorded if used.
const DIALOGS = `
for (const name of ["prompt", "confirm", "alert"])
  window[name] = () => { window.dialogs = [...(window.dialogs ?? []), name]; };
const listen = EventTarget.prototype.addEventListener;
EventTarget.prototype.addEventListener = function (type, ...rest) {
  if (type === "beforeunload") window.dialogs = [...(window.dialogs ?? []), type];
  return listen.call(this, type, ...rest);
};
`;

// How far the picture open is scrolled.
export const SCROLLED = "document.querySelector('.work .stage').scrollTop";

/** Whether the first element `selector` finds lies wholly in the window. */
async function inView(page: Page, selector: string): Promise<boolean> {
  return page.evaluate((sel: string) => {
    const box = document.querySelector(sel)!.getBoundingClientRect();
    return box.width > 0 && box.top >= 0 && box.left >= 0 && box.bottom <= innerHeight && box.right <= innerWidth;
  }, selector);
}

async function check(fixture: Fixture): Promise<string[]> {
  const [image, project, [first, second]] = await tall(fixture, 'panel test');
  const draftKey = `lightbox-draft-${project}`;
  const checked: string[] = [];

  await withServed(fixture, fixture.env, async (served) => {
    const context = await fixture.browser.newContext({ viewport: { width: 1440, height: 700 } });
    await context.addInitScript(DIALOGS);
    try {
      const page = await context.newPage();

      const drafted = (): Promise<any> =>
        page.evaluate((key: string) => JSON.parse(localStorage.getItem(key) ?? 'null'), draftKey);

      const load = async (path: string): Promise<void> => {
        await page.goto(`${served.url}${path}`);
        await page.waitForFunction(
          '[...document.images].every((image) => image.complete || !image.checkVisibility())',
        );
      };

      // A box saved with the whole project open.
      await load(`/?project=${project}`);
      const box = (await page.locator('.annotate img').boundingBox())!;
      assert(box.height > 700, `the picture is not taller than the window: ${JSON.stringify(box)}`);
      const scrolled = await page.evaluate(SCROLLED);
      assert(await page.locator('aside#review').isHidden(), 'a column with nothing to send');
      await drag(page, true, { save: true, comment: 'The tide times are too small', down: 0.05 });

      const record = 'aside#review .record[data-record^=comment]';
      assert((await page.locator(record).count()) === 1, 'the saved comment is no record in the column');
      assert((await page.evaluate(SCROLLED)) === scrolled, 'the picture scrolled');
      assert(await inView(page, record), 'the record is out of view');
      assert(await inView(page, 'aside#review button.submit'), 'the submit button is out of view');
      assert((await page.locator(`${record}.fresh`).count()) === 1, 'the new record is not marked');
      const fresh = await page.evaluate(
        (sel: string) => getComputedStyle(document.querySelector(sel)!).borderTopColor,
        record,
      );
      const pencil = await colour(page, 'pencil');
      assert(fresh === pencil, `the new record is marked in ${fresh}, not the pencil`);
      const submitText = await page.locator('aside#review button.submit').innerText();
      assert(submitText === 'Send 1 comment', `the button says ${JSON.stringify(submitText)}`);
      const unsent = await page.locator('aside#review button.unsent').innerText();
      assert(unsent === '1 comment, not sent yet', `the column says ${JSON.stringify(unsent)}`);
      const crop = (await page.locator(`${record} .crop`).boundingBox())!;
      const mark = (await page.locator(`${record} .crop-mark`).boundingBox())!;
      const inside =
        crop.x <= mark.x &&
        mark.x + mark.width <= crop.x + crop.width + 1 &&
        crop.y <= mark.y &&
        mark.y + mark.height <= crop.y + crop.height + 1;
      assert(
        inside,
        `the record's crop ${JSON.stringify(crop)} does not hold its mark ${JSON.stringify(mark)}`,
      );
      const kept = (await drafted()).images[`${image}:2`];
      assert(kept.batch === second, `kept in batch ${kept.batch}, not the version's ${second}`);
      checked.push(
        `saved on a ${Math.round(box.height)} px picture: a record in view, no scroll, the button saying '${submitText}'`,
      );

      // The same draft with the batch open alone.
      await load(`/?batch=${second}`);
      assert((await page.locator(record).count()) === 1, "the batch's column lacks the comment");
      checked.push('the comment shows with its batch open alone');

      // Back at the project.
      await load(`/?project=${project}`);
      assert((await page.locator('.mark.drafted').count()) === 1, 'the picture lacks the mark');

      // A second comment, a point, removed by its record: its mark goes.
      const area = (await page.locator('.annotate img').boundingBox())!;
      await page.mouse.click(area.x + area.width * 0.5, area.y + area.height * 0.1);
      await page.keyboard.type('Remove me');
      await page.keyboard.press('Enter');
      assert((await page.locator('.mark.drafted').count()) === 2, 'the point has no mark');
      await page.locator(`${record}[data-record$=' 2'] button`, { hasText: 'Remove' }).click();
      assert((await page.locator('.mark.drafted').count()) === 1, 'removing the record left its mark');
      assert(
        (await drafted()).images[`${image}:2`].comments.length === 1,
        'removing the record left the comment',
      );
      checked.push('removing a record removes its mark');

      // A record's words edited in place.
      await page.locator(`${record} button`, { hasText: 'Edit' }).click();
      await page.keyboard.press('ControlOrMeta+a');
      await page.keyboard.type('The tide times are far too small');
      await page.keyboard.press('Enter');
      const edited = (await drafted()).images[`${image}:2`].comments[0].text;
      assert(edited === 'The tide times are far too small', `the edit kept ${JSON.stringify(edited)}`);
      assert((await page.locator(`${record} .words`).innerText()) === edited, 'the record shows the old words');
      checked.push("a record's words edited in place");

      // Choosing a record goes to its mark.
      await page.locator(`${record} button.go`).click();
      assert(
        await page.evaluate(() => document.activeElement?.closest('.mark.drafted') !== null),
        "the record's mark is not aimed at",
      );
      checked.push('choosing a record focuses its mark');

      // Submitted from the batch: one review of it.
      await load(`/?batch=${second}`);
      await summarize(page, 'Larger times, please.');
      await submitDraft(page);
      const reviews = fixture
        .run(['db', 'export'])
        .tables.reviews.filter((row: any) => row.submitted_at);
      assert(
        JSON.stringify(reviews.map((row: any) => [row.batch, row.summary])) ===
          JSON.stringify([[second, 'Larger times, please.']]),
        JSON.stringify(reviews),
      );
      const comments = fixture.run(['db', 'export']).tables.comments;
      assert(
        JSON.stringify(comments.map((row: any) => row.text)) ===
          JSON.stringify(['The tide times are far too small']),
        JSON.stringify(comments),
      );
      assert((await drafted()) === null, `the draft stayed: ${JSON.stringify(await drafted())}`);
      await load('/');
      assert(await page.locator('aside#review').isHidden(), 'the desk still holds it');
      checked.push(`submitted as one review of batch ${second}; the column is gone`);

      // A summary alone, to an agent that waits: started, left empty, then
      // written and sent.
      fixture.awaitReview(first);
      await load(`/?batch=${first}`);
      await page.locator('.asks button.submit').click();
      assert(await page.locator('aside#review textarea').isVisible(), 'no summary to write');
      await page.locator('.work h1').click();
      assert(await page.locator('aside#review').isHidden(), 'an empty summary keeps the column');
      await summarize(page, 'All of it reads well.');
      await submitDraft(page);
      const submittedReviews = fixture
        .run(['db', 'export'])
        .tables.reviews.filter((row: any) => row.submitted_at);
      const last = submittedReviews[submittedReviews.length - 1];
      assert(
        last.batch === first && last.summary === 'All of it reads well.',
        JSON.stringify(last),
      );
      checked.push(`a summary alone sent as a review of batch ${first}`);

      await load(`/?project=${project}`);
      await drag(page, true, { save: true, down: 0.05 });

      // A narrow window: a bar at the foot, its count opening the sheet.
      await page.setViewportSize({ width: 390, height: 844 });
      assert(await inView(page, 'aside#review button.submit'), "the bar's submit button is out of view");
      assert(!(await page.locator('aside#review .records').isVisible()), 'the bar shows the records');
      await page.locator('aside#review button.unsent').click();
      assert(await page.locator('aside#review .records').isVisible(), 'the count opens no sheet');
      assert(await inView(page, 'aside#review button.submit'), "the sheet's submit button is out of view");
      checked.push('narrow: a bar with its submit button, its count opening the sheet');

      const dialogs = await page.evaluate(() => (window as any).dialogs ?? []);
      assert(dialogs.length === 0, JSON.stringify(dialogs));
      checked.push('no prompt, confirm, alert or beforeunload');
    } finally {
      await context.close();
    }
  });
  return checked;
}

if (isMain(import.meta.url)) {
  await run('panel', check);
}
