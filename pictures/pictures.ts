/**
 * lightbox's own page pictures: the desk and its receipt, in every fixture case,
 * pictured in a headless browser at a narrow and a wide window, light and dark.
 *
 *     node pictures/pictures.ts [--binary target/debug/lightbox] [--out pictures/out]
 *
 * It builds a fixture store with a built `lightbox` (`cargo build -p lightbox
 * --features local,serve,remote` first): projects of an invented app, batches
 * with manifests and flows, a clash, a folder batch, a review delivered and one
 * undelivered, comments and a note. It serves the store, pictures each case, and
 * writes the pictures with their manifest (`lightbox add --help`) under `--out`,
 * then hands them to the `lightbox` on the PATH, the person's own store, as one
 * batch (`keep`): without one there, or when it refuses, one line on stderr says
 * so and the run ends as it would. Run it on a committed worktree: the person's
 * inbox holds only batches whose commit landed (`lightbox inbox --help`), so
 * with changes not committed it keeps nothing and says so. The person's way
 * through the pages is `lightbox.flows.json` at the repo's root. Every time in
 * the store is fixed and every fixture picture drawn from fixed HTML, so a run
 * of unchanged pages writes nearly the same bytes: a few edge pixels of a page
 * may differ. One run at a time: a second waits for the first, and says so on
 * stderr.
 *
 * The run is not in `./gate.sh`: a browser is too slow for the fast gate, and
 * the pages' views are tested through `/api` there.
 */
import { type ChildProcess, spawn, spawnSync } from 'node:child_process';
import {
  accessSync,
  chmodSync,
  constants,
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  realpathSync,
  rmSync,
  statSync,
  unlinkSync,
  writeFileSync,
} from 'node:fs';
import { createRequire } from 'node:module';
import { basename, delimiter, dirname, join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { DatabaseSync } from 'node:sqlite';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import type { Browser, Page } from 'playwright';

import { withLock } from './lock.ts';

// Every time in the fixture store: 2026-11-02 09:00 UTC, then a minute on per
// row, so the pages read the same each run.
export const EPOCH = 1793610000;

// The reader's clock as each page is pictured: a day past the first batch.
export const NOW = EPOCH + 86400;

// The pixels an invented app screen is drawn at to a point, an iPhone's;
// its manifest says so, and the pages draw it at its points.
export const PHONE_SCALE = 3;

// The windows each page is pictured at, by the `width` variant's value.
export const WIDTHS: Record<string, number> = { narrow: 390, wide: 1440 };
export const APPEARANCES = ['light', 'dark'] as const;
export type Appearance = (typeof APPEARANCES)[number];

export const HARBOR = 'https://example.test/fixtures/harbor';
export const LEDGER = 'https://example.test/fixtures/ledger';
export const COMPASS = 'https://example.test/fixtures/compass';
export const BEACON = 'https://example.test/fixtures/beacon';
export const LANTERN = 'https://example.test/fixtures/lantern';
export const ALMANAC = 'https://example.test/fixtures/almanac';
export const PILOT = 'https://example.test/fixtures/pilot';
export const QUAY = 'https://example.test/fixtures/quay';
export const MOLE = 'https://example.test/fixtures/mole';

// The windows a web app's pages are drawn at, as a web render test writes them,
// by the `width` variant's value.
export const WEB: Record<string, { width: number; height: number }> = {
  wide: { width: 1440, height: 900 },
  narrow: { width: 390, height: 844 },
};

// Who submits the batch `keep` adds, as the store records it.
export const SUBMITTER = 'lightbox pictures.ts';

// The languages chosen while a page in this state is pictured; else every one.
export const CHOSEN: Record<string, string[]> = {
  languages: ['en'],
  'two-languages': ['ja', 'en'],
};

// The width and the appearance the desk's switches are at while a page in this
// state is pictured; else wide and light, as before any choice.
export const SWITCHED: Record<string, [string, string]> = {
  narrow: ['narrow', 'light'],
  'narrow-dark': ['narrow', 'dark'],
};

// How tall the page is: the document, or the desk's list, which scrolls
// within the window.
export const TALL =
  "Math.max(document.documentElement.scrollHeight, ...[...document.querySelectorAll('.desk .list')].map((list) => list.scrollHeight))";

// How tall the desk's strip of steps is, and the key buttons beside it, which
// are never to make its band taller; hidden, as on a phone, they are 0.
export const BAND = `(() => { const [steps, keys] = [".desk .steps > .run", ".desk .steps > .by"].map((one) => document.querySelector(one));
  return steps && { steps: steps.offsetHeight, keys: keys.offsetHeight }; })()`;

// The height of a reader's window, and the least a page is pictured at.
export const WINDOW = 900;

// Two frames drawn: in the first the page answers what changed (the desk
// makes its pictures anew when the window's size does), and by the second
// they are drawn.
export const FRAMES =
  'new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))';

export type Draft = {
  project: number;
  name: string;
  summary: string;
  texts: Record<string, unknown>;
  images: Record<string, Record<string, unknown>>;
};

export type PageSpec = [
  page: string,
  state: string,
  path: string,
  draft: Draft | null,
  action: string | null,
];

export type EnvMap = Record<string, string>;

export function fail(message: string): never {
  process.stderr.write(`${message}\n`);
  process.exit(1);
}

/** Lazily loads `playwright` so scripts reusing a cached fixture pay no driver import cost. */
export async function loadPlaywright(): Promise<typeof import('playwright')> {
  try {
    return await import('playwright');
  } catch {
    return createRequire(join(process.cwd(), 'package.json'))('playwright');
  }
}

export function isMain(metaUrl: string): boolean {
  if (!process.argv[1]) return false;
  try {
    return realpathSync(fileURLToPath(metaUrl)) === realpathSync(process.argv[1]);
  } catch {
    return resolve(fileURLToPath(metaUrl)) === resolve(process.argv[1]);
  }
}

function which(name: string): string | null {
  const pathEnv = process.env.PATH ?? '';
  for (const dir of pathEnv.split(delimiter)) {
    if (!dir) continue;
    const candidate = join(dir, name);
    try {
      accessSync(candidate, constants.X_OK);
      if (statSync(candidate).isFile()) return candidate;
    } catch {
      // Not executable here.
    }
  }
  return null;
}

/**
 * The directory the store is built in, empty, and removed on leaving. It is one
 * fixed place, as the batch pages name each worktree in it, so one run at a time
 * has it: another waits here.
 */
export async function place<T>(fn: (scratch: string) => Promise<T>): Promise<T> {
  const tmpRoot = realpathSync('/tmp');
  const scratch = join(tmpRoot, 'lightbox-pictures');
  return withLock(
    `${scratch}.lock`,
    async () => {
      rmSync(scratch, { recursive: true, force: true });
      mkdirSync(scratch, { recursive: true });
      try {
        return await fn(scratch);
      } finally {
        rmSync(scratch, { recursive: true, force: true });
      }
    },
    {
      onWait: () => {
        process.stderr.write(`pictures: another run has ${scratch}; waiting for it to end\n`);
      },
    },
  );
}

/**
 * What `git status` lists of the worktree `out` is in, what is under `out`
 * aside, as `lightbox add` weighs it; none when git cannot say.
 */
export function uncommitted(out: string): string[] {
  const resolved = resolve(out);
  const done = spawnSync(
    'git',
    ['-C', out, 'status', '--porcelain', '--untracked-files=all', '--', ':/', `:(exclude)${resolved}`],
    { encoding: 'utf8' },
  );
  if (done.status !== 0 || !done.stdout) return [];
  return done.stdout.split(/\r?\n/).filter((line) => line.length > 0);
}

/**
 * The pictures under `out` added to the `lightbox` on the PATH as one batch:
 * its absence or its refusal is one line on stderr, never the run's failure.
 * A change no commit describes (ADR 0029) is.
 */
export function keep(out: string): void {
  const lightbox = which('lightbox');
  if (lightbox === null) {
    process.stderr.write(`pictures: no lightbox on the PATH; the pictures stay only in ${out}\n`);
    return;
  }
  const changed = uncommitted(out);
  if (changed.length > 0) {
    process.stderr.write(
      `pictures: the worktree has changes not committed (${changed.slice(0, 3).join(', ')}): commit them and ` +
        `run again, so the batch lands; the pictures stay only in ${out}\n`,
    );
    return;
  }
  const done = spawnSync(lightbox, ['add', '--submitter', SUBMITTER, out], { encoding: 'utf8' });
  if (done.error) {
    process.stderr.write(`pictures: lightbox did not keep ${out}: ${done.error.message}\n`);
    return;
  }
  const said = `${done.stdout ?? ''}${done.stderr ?? ''}`.trim().replace(/\s+/g, ' ').slice(0, 300);
  if (done.status !== 0) {
    process.stderr.write(`pictures: lightbox did not keep ${out}: ${said}\n`);
    return;
  }
  let undescribed: string[] | undefined;
  try {
    const answer = JSON.parse(done.stdout);
    const outcomes: Record<string, number> = {};
    for (const image of answer.images) {
      outcomes[image.outcome] = (outcomes[image.outcome] ?? 0) + 1;
    }
    const counts = Object.entries(outcomes)
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([outcome, n]) => `${n} ${outcome}`)
      .join(', ');
    process.stderr.write(`pictures: lightbox batch ${answer.batch} of ${out}: ${counts}\n`);
    undescribed = answer.undescribed;
  } catch {
    process.stderr.write(`pictures: lightbox added ${out}, answering: ${said}\n`);
    return;
  }
  if (undescribed && undescribed.length > 0) {
    fail(
      'pictures: kept, but no commit says what changed in these: commit a trailer `Screen-Change: <of>: <text>` ' +
        `for each and run again (\`lightbox add --help\`): ${undescribed.join(', ')}`,
    );
  }
}

/**
 * What `lightbox` and git run with on the fixture at `scratch`, wherever it was
 * copied to: nothing of whoever runs them.
 */
export function environment(scratch: string): EnvMap {
  return {
    HOME: join(scratch, 'home'),
    PATH: `${join(scratch, 'bin')}:/usr/bin:/bin`,
    LIGHTBOX_DB: join(scratch, 'store', 'lightbox.db'),
    GIT_CONFIG_GLOBAL: '/dev/null',
    GIT_CONFIG_NOSYSTEM: '1',
    GIT_CEILING_DIRECTORIES: scratch,
    GIT_AUTHOR_NAME: 'fixture',
    GIT_AUTHOR_EMAIL: 'fixture@example.test',
    GIT_COMMITTER_NAME: 'fixture',
    GIT_COMMITTER_EMAIL: 'fixture@example.test',
    // Fixed, so each commit is the same each run.
    GIT_AUTHOR_DATE: `${EPOCH} +0000`,
    GIT_COMMITTER_DATE: `${EPOCH} +0000`,
    TZ: 'UTC',
  };
}

function capitalize(words: string): string {
  const s = words.replace(/-/g, ' ');
  return s.length === 0 ? s : s[0].toUpperCase() + s.slice(1).toLowerCase();
}

function slug(name: string): string {
  return name.toLowerCase().replace(/ /g, '-');
}

/** A store of invented projects, built with the binary under test. */
export class Fixture {
  scratch: string;
  binary: string;
  browser: Browser;
  bin: string;
  env: EnvMap;
  filed: string;

  constructor(scratch: string, binary: string, browser: Browser) {
    this.scratch = scratch;
    this.binary = binary;
    this.browser = browser;
    this.bin = join(scratch, 'bin');
    this.filed = join(scratch, 'filed');
    mkdirSync(this.bin, { recursive: true });
    mkdirSync(join(scratch, 'home'), { recursive: true });
    this.env = environment(scratch);
  }

  run(args: string[], options?: { cwd?: string; stdin?: string }): any {
    const done = spawnSync(this.binary, args, {
      cwd: options?.cwd,
      env: this.env,
      input: options?.stdin,
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
    });
    if (done.status !== 0) {
      fail(`pictures: lightbox ${JSON.stringify(args)}: ${done.stdout ?? ''}${done.stderr ?? ''}`);
    }
    return JSON.parse(done.stdout);
  }

  git(repo: string, ...args: string[]): void {
    const done = spawnSync('git', ['-C', repo, ...args], { env: this.env, encoding: 'utf8' });
    if (done.status !== 0) {
      fail(`pictures: git ${JSON.stringify(args)}: ${done.stdout ?? ''}${done.stderr ?? ''}`);
    }
  }

  repo(name: string, origin: string): string {
    const dir = join(this.scratch, name);
    mkdirSync(dir, { recursive: true });
    this.git(dir, 'init', '-q', '-b', 'main');
    this.git(dir, 'remote', 'add', 'origin', origin);
    this.git(dir, 'commit', '-q', '--allow-empty', '-m', 'first');
    return dir;
  }

  /**
   * One invented app screen, drawn from fixed HTML at a phone's size and scale:
   * 1206x2622, as an iPhone's render tests write.
   */
  async screen(
    filePath: string,
    screen: string,
    state: string,
    language: string,
    appearance: Appearance,
    round: number,
  ): Promise<void> {
    mkdirSync(dirname(filePath), { recursive: true });
    const page = await this.browser.newPage({
      viewport: { width: 402, height: 874 },
      deviceScaleFactor: PHONE_SCALE,
      colorScheme: appearance,
    });
    await page.setContent(appScreen(screen, state, language, appearance, round));
    await page.screenshot({ path: filePath });
    await page.close();
  }

  /**
   * A stand-in `factorium` that lists `checkouts` and files each issue,
   * numbered from 41, its title and body kept in `scratch/filed`, open until
   * its number is a line of `scratch/closed`; a comment on one is its number,
   * a line of `scratch/commented`. Filing and commenting fail while
   * `scratch/fail` is there. It finds them from where it is itself, so a copy
   * of the fixture files into the copy.
   */
  tracker(checkouts: Array<{ name: string; path: string; base: string }>): void {
    this.filed = join(this.scratch, 'filed');
    mkdirSync(this.filed, { recursive: true });
    writeFileSync(join(this.scratch, 'closed'), '');
    writeFileSync(join(this.scratch, 'commented'), '');
    writeFileSync(join(this.scratch, 'checkouts.json'), JSON.stringify(checkouts));
    const script = `#!/bin/sh
at=$(dirname "$0")/..
case "$1 $2" in
    "checkout list") cat "$at/checkouts.json" ;;
    "issue add")
        if test -f "$at/fail"; then echo "the daemon is not running" >&2; exit 3; fi
        n=$(($(ls "$at/filed" | wc -l) + 41))
        { echo "$4"; cat; } > "$at/filed/$n"
        echo '{"number": '$n'}' ;;
    "issue list")
        rows=
        for n in $(ls "$at/filed"); do
            if ! grep -qx $n "$at/closed"; then rows="$rows\${rows:+, }{\\"number\\": $n}"; fi
        done
        echo "[$rows]" ;;
    "issue comment")
        if test -f "$at/fail"; then echo "the daemon is not running" >&2; exit 3; fi
        if grep -qx $4 "$at/closed"; then echo '{"error": {"code": "closed", "message": "it is closed"}}'; exit 1; fi
        echo $4 >> "$at/commented"
        echo '{"number": '$4'}' ;;
    # Asked only after a comment failed, and one that failed is not there.
    "issue show") echo '{"comments": []}' ;;
    *) exit 2 ;;
esac
`;
    const standIn = join(this.bin, 'factorium');
    writeFileSync(standIn, script);
    chmodSync(standIn, 0o755);
  }

  /**
   * The store, and each page to picture: `[page, state, path, draft, action]`,
   * `action` what a person does on the page first (`ACTIONS`).
   */
  async build(): Promise<PageSpec[]> {
    const harbor = this.repo('harbor', HARBOR);
    const ledger = this.repo('ledger', LEDGER);
    const compass = this.repo('compass', COMPASS);
    const beacon = this.repo('beacon', BEACON);
    const lantern = this.repo('lantern', LANTERN);
    const almanac = this.repo('almanac', ALMANAC);
    const pilot = this.repo('pilot', PILOT);
    this.tracker([{ name: 'harbor', path: harbor, base: 'main' }]);

    const flows = {
      kind: 'lightbox.flows',
      version: 1,
      flows: [
        {
          name: "Check today's tide",
          description: 'A sailor opens Harbor and reads the next high water',
          steps: [
            { name: 'Open', description: 'The first screen, before signing in', screen: 'home', state: 'start' },
            { name: 'Signed in', description: "Home with the sailor's own harbour", screen: 'home', state: 'signed-in' },
            { name: 'Tides', description: "The day's tides, high and low", screen: 'tides', state: 'list' },
          ],
        },
        {
          name: 'Set an alert',
          description: 'A sailor asks to be told before low water',
          steps: [
            { name: 'Settings', description: 'Where alerts are turned on', screen: 'settings', state: 'default' },
            { name: 'Alert on', description: 'The alert, set for an hour before', screen: 'alerts', state: 'on' },
          ],
        },
      ],
    };
    writeFileSync(join(harbor, 'lightbox.flows.json'), JSON.stringify(flows));

    const states: Array<[string, string]> = [
      ['home', 'start'],
      ['home', 'signed-in'],
      ['tides', 'list'],
      ['tides', 'empty'],
      ['settings', 'default'],
    ];
    const variants: Array<[string, Appearance]> = [];
    for (const language of ['en', 'ja']) {
      for (const appearance of APPEARANCES) {
        variants.push([language, appearance]);
      }
    }
    const out = join(harbor, 'render');

    const render = async (
      roundOf: (screen: string, state: string) => number,
      manifestVariant: (
        relPath: string,
        variant: { language: string; appearance: Appearance },
      ) => { language: string; appearance: Appearance } = (_p, v) => v,
    ) => {
      const images: Record<string, unknown> = {};
      for (const [screen, state] of states) {
        for (const [language, appearance] of variants) {
          const relPath = `${language}-${appearance}/${screen}-${state}.png`;
          await this.screen(join(out, relPath), screen, state, language, appearance, roundOf(screen, state));
          const variant = { language, appearance };
          images[relPath] = {
            screen,
            state,
            variants: manifestVariant(relPath, variant),
            scale: PHONE_SCALE,
          };
        }
      }
      writeFileSync(join(out, 'lightbox.json'), JSON.stringify({ kind: 'lightbox.manifest', version: 1, images }));
    };

    // Batch 1, on main: every screen state.
    await render(() => 1);
    const first = this.run(['add', '--submitter', 'harbor render test', out], { cwd: harbor });

    // Batch 2, on proving: home signed in and the tides list change,
    // and the picture at a dark settings path was rendered light: a clash.
    this.git(harbor, 'checkout', '-q', '-b', 'proving');
    this.git(harbor, 'commit', '-q', '--allow-empty', '-m', 'tides');

    const clashed = (
      relPath: string,
      variant: { language: string; appearance: Appearance },
    ): { language: string; appearance: Appearance } =>
      relPath === 'en-dark/settings-default.png' ? { language: 'en', appearance: 'light' } : variant;

    const isChanged = (screen: string, state: string) =>
      (screen === 'home' && state === 'signed-in') || (screen === 'tides' && state === 'list');
    await render((screen, state) => (isChanged(screen, state) ? 2 : 1), clashed);
    await this.screen(join(out, 'en-dark/settings-default.png'), 'settings', 'default', 'en', 'light', 1);
    const second = this.run(['add', '--submitter', 'harbor render test', out], { cwd: harbor });

    // Batch 3: pictures no manifest names, grouped by their folder.
    const loose = join(harbor, 'docs');
    await this.screen(join(loose, 'store/listing-1.png'), 'tides', 'list', 'en', 'light', 2);
    await this.screen(join(loose, 'store/listing-2.png'), 'home', 'signed-in', 'en', 'light', 2);
    await this.screen(join(harbor, 'icon.png'), 'home', 'start', 'en', 'dark', 1);
    const third = this.run(['add', '--submitter', 'felix', loose, join(harbor, 'icon.png')], { cwd: harbor });

    // The ledger project: one batch of loose pictures, its review undelivered,
    // no checkout being its.
    const ledgerScreens: Array<[string, string]> = [
      ['tides', 'empty'],
      ['settings', 'default'],
    ];
    for (let n = 0; n < ledgerScreens.length; n++) {
      const [screen, state] = ledgerScreens[n];
      await this.screen(join(ledger, `screens/${screen}.png`), screen, state, 'en', 'light', n + 1);
    }
    const fourth = this.run(['add', '--submitter', 'ledger agent', join(ledger, 'screens')], { cwd: ledger });

    const imageMap = this.images();
    // The variant the desk and the flows show, so a flow's step leads to its comments.
    const signedInPath = 'render/en-light/home-signed-in.png';
    const signedIn = imageMap.get(imageKey(HARBOR, signedInPath))!;
    const tides = imageMap.get(imageKey(HARBOR, 'render/en-light/tides-list.png'))!;
    const review = {
      kind: 'lightbox.review',
      version: 1,
      batch: second.batch,
      summary: 'The tides read well; home crowds the harbour name.',
      images: [
        {
          image: signedIn,
          version: 2,
          verdict: 'needs_change',
          comments: [
            { geometry: { shape: 'point', x: 240, y: 370 }, text: 'The harbour name is clipped' },
            {
              geometry: { shape: 'region', x: 80, y: 1200, width: 1040, height: 480 },
              text: 'Too much space under the next tide',
            },
          ],
        },
        { image: tides, version: 2, verdict: 'pass', comments: [] },
      ],
    };
    const submitted = this.run(['submit', '-'], { stdin: JSON.stringify(review) });
    this.run(['done', String(submitted.comments[0]), '--note', "Shortened to the harbour's own name"]);
    const ledgerImage = imageMap.get(imageKey(LEDGER, 'screens/tides.png'))!;
    this.run(['submit', '-'], {
      stdin: JSON.stringify({
        kind: 'lightbox.review',
        version: 1,
        batch: fourth.batch,
        summary: 'The empty state needs a way forward.',
        images: [{ image: ledgerImage, version: 1, verdict: 'needs_change', comments: [] }],
      }),
    });

    // Batch 5: home signed in again, after the review: its third version.
    await render(
      (screen, state) => (screen === 'home' && state === 'signed-in' ? 3 : isChanged(screen, state) ? 2 : 1),
      clashed,
    );
    await this.screen(join(out, 'en-dark/settings-default.png'), 'settings', 'default', 'en', 'light', 1);
    const fifth = this.run(['add', '--submitter', 'harbor render test', out], { cwd: harbor });

    // The compass project: a picture passed, then changed, beside a new one,
    // one changed by a word and one changed whole, in a batch an agent waits on (`lightbox review`).
    const shots = join(compass, 'shots');
    await this.screen(join(shots, 'tides.png'), 'tides', 'list', 'en', 'light', 1);
    await this.screen(join(shots, 'warnings.png'), 'settings', 'default', 'en', 'light', 1);
    await this.screen(join(shots, 'welcome.png'), 'home', 'start', 'en', 'light', 1);
    const sixth = this.run(['add', '--submitter', 'compass agent', shots], { cwd: compass });
    const compassTides = this.images().get(imageKey(COMPASS, 'shots/tides.png'))!;
    this.run(['submit', '-'], {
      stdin: JSON.stringify({
        kind: 'lightbox.review',
        version: 1,
        batch: sixth.batch,
        summary: 'Good.',
        images: [{ image: compassTides, version: 1, verdict: 'pass', comments: [] }],
      }),
    });
    await this.screen(join(shots, 'tides.png'), 'tides', 'list', 'en', 'light', 2);
    await this.screen(join(shots, 'home.png'), 'home', 'signed-in', 'en', 'light', 1);
    await this.screen(join(shots, 'warnings.png'), 'settings', 'default', 'en', 'light', 3);
    await this.screen(join(shots, 'welcome.png'), 'home', 'start', 'en', 'dark', 1);
    const seventh = this.run(['add', '--submitter', 'compass agent', shots], { cwd: compass });

    await this.beacon(beacon);
    await this.lantern(lantern);

    // What agents expect (ADR 0013): of the harbor project, one about a picture;
    // of the almanac project, which has no picture at all.
    this.expects(
      harbor,
      'The tides say which harbour they are of',
      "Flow *Check today's tide*, step 3: the list names no harbour,\nso a sailor with two cannot tell them apart.",
      '--image',
      'render/en-light/tides-list.png',
      '--version',
      '2',
    );
    this.expects(
      harbor,
      'An alert can be turned off where it was turned on',
      'Flow *Set an alert*: no step turns it off.',
    );
    this.expects(almanac, "A year's moons fit one page", 'Twelve months, four phases each.');

    // One the person judged before: ignored, with why.
    const judged = this.expects(
      harbor,
      'A tide is told by a bell',
      "Flow *Check today's tide*: no sound at high water.",
    );
    this.run(['submit', '-'], {
      stdin: JSON.stringify({
        kind: 'lightbox.review',
        version: 1,
        batch: null,
        summary: '',
        images: [],
        texts: [{ text: judged, verdict: 'ignore', note: 'A harbour is loud enough' }],
      }),
    });

    const eighth = await this.pilot(pilot);
    this.expects(pilot, 'A chart says when it was surveyed', 'Flow *Read a chart*: no step says the year.');
    this.fixTimes([seventh.batch, eighth]);

    // What was filed so far is done with: the next review is a new issue.
    const filedNames = readdirSync(this.filed);
    writeFileSync(join(this.scratch, 'closed'), filedNames.map((n) => `${n}\n`).join(''));

    const projects = this.projectIds();
    const harborId = projects.get(HARBOR)!;
    const ledgerId = projects.get(LEDGER)!;
    const compassId = projects.get(COMPASS)!;
    const beaconId = projects.get(BEACON)!;
    const almanacId = projects.get(ALMANAC)!;
    const lanternId = projects.get(LANTERN)!;
    const pilotId = projects.get(PILOT)!;

    const exported = this.run(['db', 'export']).tables;
    const versions = new Map<string, any>();
    for (const row of exported.versions) {
      versions.set(`${row.image}:${row.seq}`, row);
    }

    const commented = (
      imageId: number,
      relPath: string,
      title: string,
      seq: number,
      batch: number,
      comments: Array<Record<string, unknown>>,
    ): Record<string, Record<string, unknown>> => {
      const row = versions.get(`${imageId}:${seq}`);
      return {
        [`${imageId}:${seq}`]: {
          image: imageId,
          version: seq,
          verdict: null,
          comments,
          batch,
          path: relPath,
          title,
          sha256: row.sha256,
          width: row.width,
          height: row.height,
        },
      };
    };

    // The harbor project's one draft (page.js), as the pages keep it: a few records, then many.
    const signedInStep = "Check today's tide, Signed in";
    const tidesStep = "Check today's tide, Tides";
    const draft: Draft = {
      project: harborId,
      name: 'harbor',
      summary: 'Closer; one more pass on the header.',
      texts: {},
      images: commented(signedIn, signedInPath, signedInStep, 3, fifth.batch, [
        { geometry: { shape: 'point', x: 600, y: 160 }, text: 'Centre the title' },
        {
          geometry: { shape: 'region', x: 64, y: 560, width: 1076, height: 360 },
          text: 'This card could be one line',
        },
      ]),
    };
    const many: Draft = {
      ...draft,
      images: {
        ...draft.images,
        ...commented(
          imageMap.get(imageKey(HARBOR, 'render/ja-light/tides-list.png'))!,
          'render/ja-light/tides-list.png',
          tidesStep,
          2,
          second.batch,
          [
            {
              geometry: { shape: 'region', x: 40, y: 300, width: 1120, height: 900 },
              text: 'The rows sit too close in Japanese',
            },
            { geometry: { shape: 'point', x: 1100, y: 90 }, text: 'Is this the right symbol?' },
          ],
        ),
      },
    };

    // The text items judged, one of them with no reason yet.
    const texts = exported.texts.filter((row: any) => row.project === harborId);
    const verdicts = ['accept', 'ignore'];
    const agreedTexts: Record<string, unknown> = {};
    for (let i = 0; i < Math.min(texts.length, verdicts.length); i++) {
      const row = texts[i];
      agreedTexts[String(row.id)] = { text: row.id, verdict: verdicts[i], note: '', title: row.title };
    }
    const agreed: Draft = { ...draft, summary: '', images: {}, texts: agreedTexts };
    const firstAgreedEntries = Object.entries(agreed.texts).slice(0, 1);
    const firstAgreed: Draft = { ...agreed, texts: Object.fromEntries(firstAgreedEntries) };

    if (!(first.batch < second.batch && second.batch < third.batch)) {
      fail(`pictures: unexpected batch ordering: ${first.batch}, ${second.batch}, ${third.batch}`);
    }

    const desk = (project: number, card: string, step = 1, state = 1): string =>
      '/?' +
      new URLSearchParams({
        project: String(project),
        card,
        step: String(step),
        state: String(state),
      }).toString();

    const tide = "flow:Check today's tide";
    const log = 'flow:Read the log';
    const shotsCard = 'directory:shots';
    const sent =
      `/?batch=${eighth}&` + new URLSearchParams({ card: 'flow:Share a chart', step: '2' }).toString();
    const chartSent = commented(
      this.images().get(imageKey(PILOT, 'render/chart-sent.png'))!,
      'render/chart-sent.png',
      'Share a chart, Chart sent',
      2,
      eighth,
      [],
    );
    const passed: Draft = {
      project: pilotId,
      name: 'pilot',
      summary: '',
      texts: {},
      images: Object.fromEntries(
        Object.entries(chartSent).map(([key, one]) => [key, { ...one, verdict: 'pass' }]),
      ),
    };

    return [
      // What `/` opens first, the list with a card in each group, and
      // the switcher over it, another project having something new.
      ['desk', 'every-group', '/', null, null],
      ['desk', 'unfolded', `/?project=${pilotId}`, null, 'unfold'],
      ['desk', 'switcher', '/', null, 'switch'],
      ['desk', 'in-chinese', desk(pilotId, 'flow:Share a chart', 2), null, null],
      ['receipt', 'in-chinese', desk(harborId, tide, 2), many, 'submit'],
      // Each level, then both marks; "versions" is a picture commented on.
      ['desk', 'never-looked-at', desk(pilotId, 'flow:Mark a buoy', 2), null, null],
      ['desk', 'looked-at', desk(pilotId, 'flow:Mark a buoy', 1), null, null],
      ['desk', 'aligned', desk(pilotId, 'flow:Plot a course', 1), null, null],
      ['desk', 'acted-on', desk(pilotId, 'flow:Share a chart', 2), null, null],
      ['desk', 'changed', desk(pilotId, 'flow:Measure a depth', 2), null, null],
      ['desk', 'versions', desk(harborId, tide, 2), null, null],
      ['desk', 'undelivered', `/?project=${ledgerId}`, null, null],
      ['desk', 'other-states', desk(harborId, tide, 3, 2), null, null],
      ['desk', 'new', desk(lanternId, log, 3), null, null],
      ['desk', 'no-visible-change', desk(lanternId, log, 2), null, null],
      ['desk', 'gap', desk(lanternId, log, 4), null, null],
      ['desk', 'web', desk(lanternId, log, 1), null, null],
      ['desk', 'side-by-side', desk(lanternId, log, 1), null, 'side-by-side'],
      ['desk', 'small-change', desk(compassId, shotsCard, 3), null, null],
      ['desk', 'whole-change', desk(compassId, shotsCard, 4), null, null],
      ['desk', 'held', desk(compassId, shotsCard, 3), null, 'hold'],
      ['desk', 'commented', desk(harborId, tide, 2), many, null],
      ['desk', 'unsent', `/?project=${pilotId}`, many, null],
      ['receipt', 'desk', desk(harborId, tide, 2), many, 'submit'],
      ['desk', 'texts', desk(harborId, 'texts'), null, null],
      ['desk', 'texts-judged', desk(harborId, 'texts'), agreed, null],
      ['desk', 'only-texts', `/?project=${almanacId}`, null, null],
      ['desk', 'clashes', desk(harborId, 'clashes'), null, null],
      ['receipt', 'texts', desk(harborId, 'texts'), firstAgreed, 'submit'],
      ['desk', 'languages', desk(harborId, tide), null, 'picker'],
      ['desk', 'narrow', desk(lanternId, log, 1), null, null],
      ['desk', 'narrow-dark', desk(lanternId, log, 1), null, null],
      ['desk', 'only-in-dark', desk(lanternId, log, 3, 2), null, null],
      ['desk', 'with-deleted', `/?project=${beaconId}`, null, null],
      ['desk', 'deleted', `/?project=${beaconId}`, null, 'deleted'],
      ['desk', 'judged', desk(harborId, 'texts'), null, 'judged'],
      // Nothing deleted, and no text item.
      ['desk', 'neither', desk(compassId, shotsCard), null, null],
      // One batch alone: one an agent waits on, and one none does.
      ['desk', 'batch-awaited', `/?batch=${eighth}`, null, null],
      ['desk', 'batch', `/?batch=${second.batch}`, null, null],
      ['desk', 'batch-all', `/?batch=${second.batch}&all=1`, null, null],
      ['desk', 'two-languages', desk(harborId, tide, 2), null, 'picker'],
      // A comment drawn, written and saved; the review folded, and as
      // a phone's sheet; a batch's, its summary being written.
      ['desk', 'drawing', desk(harborId, tide, 2), null, 'drawing'],
      ['desk', 'writing', desk(harborId, tide, 2), null, 'writing'],
      ['desk', 'saved', desk(harborId, tide, 2), null, 'saved'],
      ['desk', 'folded', desk(harborId, tide, 2), many, 'fold'],
      ['desk', 'sheet', desk(harborId, tide, 2), many, 'sheet'],
      ['desk', 'batch-summary', sent, null, 'summarize'],
      ['desk', 'batch-judged', sent, passed, null],
      ['receipt', 'awaited', sent, passed, 'submit'],
      ['desk', 'looked-again', desk(pilotId, 'flow:Share a chart', 2), null, 'look'],
      ['receipt', 'one', desk(harborId, tide, 2), draft, 'submit'],
      ['receipt', 'joined', desk(harborId, tide, 2), draft, 'join'],
      ['receipt', 'some-unsent', desk(harborId, tide, 2), many, 'submit-one'],
      ['receipt', 'undelivered', `/?project=${ledgerId}`, null, 'receipt'],
    ];
  }

  /** A text item of the project `repo` is, `about` one of its versions: its id. */
  expects(repo: string, title: string, body: string, ...about: string[]): number {
    return this.run(['add-text', '--title', title, '--body', body, '--submitter', 'trot-cli', ...about], {
      cwd: repo,
    }).text;
  }

  /**
   * The beacon project: a run of every screen, then one whose tests and flow
   * file dropped a flow, a step, two screen states and a loose picture.
   */
  async beacon(repo: string): Promise<void> {
    const step = (name: string, screen: string, state: string) => ({
      name,
      description: `The ${screen} screen, ${state}`,
      screen,
      state,
    });
    const find = {
      name: 'Find a light',
      description: 'A sailor looks up a lighthouse',
      steps: [step('Open', 'home', 'signed-in'), step('Tides', 'tides', 'list')],
    };
    const joinFlow = {
      name: 'Join',
      description: 'A sailor opens the app and signs in',
      steps: [step('Welcome', 'home', 'start'), step('Signed in', 'home', 'signed-in')],
    };
    const out = join(repo, 'render');

    const render = async (
      states: Array<[string, string]>,
      loose: string[],
      flows: Array<Record<string, unknown>>,
    ) => {
      rmSync(out, { recursive: true, force: true });
      const images: Record<string, unknown> = {};
      for (const [screen, state] of states) {
        for (const language of ['en', 'ja']) {
          const relPath = `${language}/${screen}-${state}.png`;
          await this.screen(join(out, relPath), screen, state, language, 'light', 1);
          images[relPath] = { screen, state, variants: { language }, scale: PHONE_SCALE };
        }
      }
      for (let n = 0; n < loose.length; n++) {
        await this.screen(join(out, `store/${loose[n]}.png`), 'tides', 'list', 'en', 'dark', n + 1);
      }
      writeFileSync(join(out, 'lightbox.json'), JSON.stringify({ kind: 'lightbox.manifest', version: 1, images }));
      writeFileSync(
        join(repo, 'lightbox.flows.json'),
        JSON.stringify({ kind: 'lightbox.flows', version: 1, flows }),
      );
      this.git(repo, 'commit', '-q', '--allow-empty', '-m', `${states.length} states`);
      this.run(['add', '--submitter', 'beacon render test', out], { cwd: repo });
    };

    await render(
      [
        ['home', 'start'],
        ['home', 'signed-in'],
        ['tides', 'list'],
        ['tides', 'empty'],
      ],
      ['listing-1', 'listing-2'],
      [find, joinFlow],
    );
    await render([['home', 'signed-in']], ['listing-1'], [{ ...find, steps: find.steps.slice(0, 1) }]);
  }

  /**
   * A run of `repo`'s tests, an app of charts: `flows`, each by its name its
   * steps' names, and a picture of each step in `drawn`, by its state the round
   * it is drawn at; `stray`, when given, the appearance and the round of the
   * picture at one more path, a state of no flow. Its batch.
   */
  async charts(
    repo: string,
    flows: Record<string, string[]>,
    drawn: Record<string, number>,
    stray: [Appearance, number] | null = null,
  ): Promise<number> {
    const out = join(repo, 'render');
    rmSync(out, { recursive: true, force: true });
    mkdirSync(out, { recursive: true });
    writeFileSync(
      join(repo, 'lightbox.flows.json'),
      JSON.stringify({
        kind: 'lightbox.flows',
        version: 1,
        flows: Object.entries(flows).map(([name, steps]) => ({
          name,
          description: `A pilot wants to ${name.toLowerCase()}`,
          steps: steps.map((step) => ({
            name: step,
            description: `${step}, as the pilot sees it`,
            screen: slug(name),
            state: slug(step),
          })),
        })),
      }),
    );

    const images: Record<string, unknown> = {};
    const draw = async (
      relPath: string,
      screen: string,
      state: string,
      appearance: Appearance,
      round: number,
    ) => {
      const page = await this.browser.newPage({ viewport: WEB.wide });
      await page.setContent(chartPage(screen, state, round));
      await page.screenshot({ path: join(out, relPath) });
      await page.close();
      images[relPath] = { screen, state, variants: { appearance }, scale: 1 };
    };

    for (const [name, steps] of Object.entries(flows)) {
      for (const step of steps) {
        const s = slug(step);
        if (s in drawn) {
          await draw(`${s}.png`, slug(name), s, 'light', drawn[s]);
        }
      }
    }
    if (stray) {
      await draw('legend.png', 'legend', 'open', stray[0], stray[1]);
    }
    writeFileSync(join(out, 'lightbox.json'), JSON.stringify({ kind: 'lightbox.manifest', version: 1, images }));

    const said: Record<string, string> = {
      'depth-shown':
        'The depth at low water now stands first, over the channels, so it is read without looking for it.',
      'chart-sent': 'The screen names the mate the chart was sent to.',
    };
    const told: string[] = [];
    for (const [name, steps] of Object.entries(flows)) {
      for (const step of steps) {
        const s = slug(step);
        if (drawn[s] === 2) {
          told.push(`Screen-Change: ${slug(name)}/${s}: ${said[s]}`);
        }
      }
    }
    this.git(repo, 'commit', '-q', '--allow-empty', '-m', ['charts', '', ...told].join('\n'));
    return this.run(['add', '--submitter', 'chart render test', out], { cwd: repo }).batch;
  }

  /**
   * The person's looks at the project `origin`: at the first version of each
   * picture in `looks`, by its name under `out`, as many as it says, an hour apart.
   */
  looked(origin: string, looks: Record<string, number>, out = 'render'): void {
    const imageMap = this.images();
    for (const [name, times] of Object.entries(looks)) {
      const id = imageMap.get(imageKey(origin, `${out}/${name}.png`))!;
      for (let n = 0; n < times; n++) {
        this.run(['look', String(id), '--version', '1', '--at', String(EPOCH + 3600 * (8 + n))]);
      }
    }
  }

  /**
   * The pilot project, a card in each group of the desk's list, the flow file
   * in the other order; one flow dropped, one no test draws yet, a clash, and a
   * batch an agent waits on, which it answers.
   */
  async pilot(repo: string): Promise<number> {
    const flows: Record<string, string[]> = {
      'Plot a course': ['Start point', 'End point'],
      'Read a chart': ['Whole chart', 'Close in'],
      'Fold a chart': ['Folded'],
      'Mark a buoy': ['Pick a buoy', 'Buoy marked'],
      'Measure a depth': ['Pick a place', 'Depth shown'],
      'Share a chart': ['Pick a mate', 'Chart sent'],
    };
    const steps: string[] = [];
    for (const [name, flowSteps] of Object.entries(flows)) {
      if (name === 'Fold a chart') continue;
      for (const s of flowSteps) steps.push(slug(s));
    }
    const firstDrawn: Record<string, number> = { printed: 1 };
    for (const s of steps) firstDrawn[s] = 1;
    const first = await this.charts(repo, { ...flows, 'Print a chart': ['Printed'] }, firstDrawn, ['dark', 1]);
    this.looked(PILOT, {
      'start-point': 3,
      'end-point': 3,
      'whole-chart': 3,
      'close-in': 1,
      'pick-a-buoy': 1,
      'pick-a-place': 1,
      'depth-shown': 1,
      'pick-a-mate': 1,
      'chart-sent': 1,
    });
    const sent = this.run(['submit', '-'], {
      stdin: JSON.stringify({
        kind: 'lightbox.review',
        version: 1,
        batch: first,
        summary: '',
        images: [
          {
            image: this.images().get(imageKey(PILOT, 'render/chart-sent.png'))!,
            version: 1,
            verdict: 'needs_change',
            comments: [
              {
                geometry: { shape: 'region', x: 340, y: 210, width: 760, height: 60 },
                text: 'Say who it was sent to',
              },
            ],
          },
        ],
      }),
    });
    this.run(['done', String(sent.comments[0]), '--note', 'It names the mate it was sent to']);
    const secondDrawn: Record<string, number> = {};
    for (const s of steps) secondDrawn[s] = 1;
    secondDrawn['depth-shown'] = 2;
    secondDrawn['chart-sent'] = 2;
    return this.charts(repo, flows, secondDrawn, ['light', 2]);
  }

  /** Two projects where nothing is new, every flow aligned. */
  async still(): Promise<void> {
    const entries: Array<[string, string]> = [
      ['quay', QUAY],
      ['mole', MOLE],
    ];
    for (const [name, origin] of entries) {
      await this.charts(
        this.repo(name, origin),
        { 'Plot a course': ['Start point', 'End point'], 'Read a chart': ['Whole chart'] },
        { 'start-point': 1, 'end-point': 1, 'whole-chart': 1 },
      );
      this.looked(origin, { 'start-point': 3, 'end-point': 4, 'whole-chart': 3 });
    }
    this.fixTimes([]);
  }

  /**
   * The lantern project, a web app's pages at a window's size: its front page
   * changed, its archive changed by a shade no eye finds, its entry page new,
   * and its search page, a step no test draws. Each is drawn wide and narrow,
   * light and dark, but the entry read by night, only in the dark.
   */
  async lantern(repo: string): Promise<void> {
    const flows = {
      kind: 'lightbox.flows',
      version: 1,
      flows: [
        {
          name: 'Read the log',
          description: "A keeper opens the log and finds a night's entry",
          steps: [
            { name: 'Front page', description: 'The latest nights, newest first', screen: 'front', state: 'latest' },
            { name: 'Archive', description: 'Every month, by year', screen: 'archive', state: 'years' },
            { name: 'Entry', description: "One night's entry, whole", screen: 'entry', state: 'open' },
            { name: 'Search', description: 'Entries that name a ship', screen: 'search', state: 'results' },
          ],
        },
      ],
    };
    writeFileSync(join(repo, 'lightbox.flows.json'), JSON.stringify(flows));
    const out = join(repo, 'render');
    mkdirSync(out, { recursive: true });

    const render = async (round: number, states: Array<[string, string]>) => {
      const images: Record<string, unknown> = {};
      for (const [screen, state] of states) {
        for (const [width, window] of Object.entries(WEB)) {
          const appearances: readonly Appearance[] = state !== 'night' ? APPEARANCES : ['dark'];
          for (const appearance of appearances) {
            const relPath = `${width}-${appearance}/${screen}-${state}.png`;
            mkdirSync(dirname(join(out, relPath)), { recursive: true });
            const page = await this.browser.newPage({ viewport: window });
            await page.setContent(webPage(screen, appearance, round));
            await page.screenshot({ path: join(out, relPath) });
            await page.close();
            images[relPath] = { screen, state, variants: { width, appearance }, scale: 1 };
          }
        }
      }
      writeFileSync(join(out, 'lightbox.json'), JSON.stringify({ kind: 'lightbox.manifest', version: 1, images }));
      this.git(
        repo,
        'commit',
        '-q',
        '--allow-empty',
        '-m',
        `round ${round}` + (round === 2 ? '\n\nScreen-Change: front: A new night stands first in the log.' : ''),
      );
      this.run(['add', '--submitter', 'lantern render test', out], { cwd: repo });
    };

    await render(1, [
      ['front', 'latest'],
      ['archive', 'years'],
    ]);
    await render(2, [
      ['front', 'latest'],
      ['archive', 'years'],
      ['entry', 'open'],
      ['entry', 'night'],
    ]);
  }

  /** A copy of the store, served, and what is filed meanwhile undone. */
  async copied<T>(fn: (served: Served) => Promise<T>): Promise<T> {
    const store = this.env.LIGHTBOX_DB;
    const copy = join(this.scratch, 'copy');
    const before = new Set(readdirSync(this.filed));
    cpSync(dirname(store), copy, { recursive: true });
    try {
      return await withServed(this, { ...this.env, LIGHTBOX_DB: join(copy, basename(store)) }, fn);
    } finally {
      rmSync(copy, { recursive: true, force: true });
      for (const issue of readdirSync(this.filed)) {
        if (!before.has(issue)) {
          unlinkSync(join(this.filed, issue));
        }
      }
    }
  }

  images(): Map<string, number> {
    const exported = this.run(['db', 'export']).tables;
    const originById = new Map<number, string>();
    for (const row of exported.projects) {
      originById.set(row.id, row.origin);
    }
    const map = new Map<string, number>();
    for (const row of exported.images) {
      map.set(imageKey(`https://${originById.get(row.project)}`, row.path), row.id);
    }
    return map;
  }

  projectIds(): Map<string, number> {
    const exported = this.run(['db', 'export']).tables;
    const map = new Map<string, number>();
    for (const row of exported.projects) {
      map.set(`https://${row.origin}`, row.id);
    }
    return map;
  }

  /**
   * Every time the store holds but a look's, given as it is made, fixed: a
   * batch an hour after the one before it, a review twenty minutes after its
   * batch, what was done of it twenty more, the text items from twelve hours
   * on; and the batches `awaited` awaited.
   */
  fixTimes(awaited: number[]): void {
    const db = new DatabaseSync(this.env.LIGHTBOX_DB);
    try {
      db.exec(`UPDATE batches SET created_at = ${EPOCH} + 3600 * id`);
      db.exec(
        `UPDATE reviews SET submitted_at = 1200 + coalesce((SELECT created_at FROM batches b WHERE b.id = batch), ${EPOCH} + 3600 * 16) WHERE submitted_at IS NOT NULL`,
      );
      for (const table of ['comments', 'verdicts']) {
        db.exec(
          `UPDATE ${table} SET done_at = 1200 + (SELECT submitted_at FROM reviews r WHERE r.id = review) WHERE done_at IS NOT NULL`,
        );
      }
      db.exec(`UPDATE texts SET created_at = ${EPOCH} + 3600 * (12 + id)`);
    } finally {
      db.close();
    }
    for (const batch of awaited) {
      this.awaitReview(batch);
    }
  }

  /**
   * Batch `batch` awaited, its review open, as `lightbox review` leaves it
   * while it waits for the person.
   */
  awaitReview(batch: number): void {
    const db = new DatabaseSync(this.env.LIGHTBOX_DB);
    try {
      db.prepare('UPDATE batches SET awaited = 1 WHERE id = ?').run(batch);
      db.prepare("INSERT INTO reviews (batch, summary, submitted_at, delivery) VALUES (?, '', NULL, 'pending')").run(
        batch,
      );
    } finally {
      db.close();
    }
  }
}

function imageKey(origin: string, relPath: string): string {
  return `${origin}\0${relPath}`;
}

/** `lightbox serve` on loopback with `env`, ended on leaving. */
export class Served {
  child: ChildProcess;
  url: string;

  private constructor(child: ChildProcess, url: string) {
    this.child = child;
    this.url = url;
  }

  static async start(fixture: Fixture, env: EnvMap): Promise<Served> {
    mkdirSync(dirname(env.LIGHTBOX_DB), { recursive: true });
    const child = spawn(fixture.binary, ['serve', '--listen', '127.0.0.1:0'], {
      env,
      stdio: ['ignore', 'pipe', 'ignore'],
    });
    const line = await new Promise<string>((resolveLine, rejectLine) => {
      const rl = createInterface({ input: child.stdout! });
      let settled = false;
      rl.once('line', (text) => {
        settled = true;
        rl.close();
        resolveLine(text);
      });
      child.once('exit', (code, signal) => {
        if (!settled) {
          settled = true;
          rl.close();
          rejectLine(new Error(`lightbox serve exited before announcing URL (code=${code}, signal=${signal})`));
        }
      });
      child.once('error', (error) => {
        if (!settled) {
          settled = true;
          rl.close();
          rejectLine(error);
        }
      });
    });
    const said = JSON.parse(line);
    return new Served(child, said.serving);
  }

  async close(): Promise<void> {
    if (this.child.exitCode !== null || this.child.signalCode !== null) return;
    const exited = new Promise<void>((resolveExit) => {
      this.child.once('exit', () => resolveExit());
    });
    this.child.kill('SIGTERM');
    await exited;
  }
}

export async function withServed<T>(
  fixture: Fixture,
  env: EnvMap,
  fn: (served: Served) => Promise<T>,
): Promise<T> {
  const served = await Served.start(fixture, env);
  try {
    return await fn(served);
  } finally {
    await served.close();
  }
}

/**
 * Waits until `serve` at `url` has measured how much each changed picture of
 * the desk differs (ADR 0020), which it does apart once a page first shows it:
 * at most 30 seconds, then the pages say what is known.
 */
export async function measured(url: string): Promise<void> {
  const desk = async (query = ''): Promise<any> => {
    const response = await fetch(`${url}/api/${query}`);
    return response.json();
  };

  const known = async (project: { id: number }): Promise<boolean> => {
    const cards = (await desk(`?project=${project.id}`)).open.cards;
    for (const card of cards) {
      for (const step of card.steps) {
        for (const state of step.states) {
          for (const picture of [...state.pictures, ...(state.folded ?? [])]) {
            if (picture.alignment?.mark === 'changed' && !('said' in picture)) {
              return false;
            }
          }
        }
      }
    }
    return true;
  };

  const projects: Array<{ id: number }> = (await desk()).projects;
  for (let i = 0; i < 60; i++) {
    let allKnown = true;
    for (const project of projects) {
      if (!(await known(project))) allKnown = false;
    }
    if (allKnown) return;
    await new Promise((r) => setTimeout(r, 500));
  }
}

/**
 * A box dragged across the commented picture, from `down` its left side to the
 * right; let go and `comment` typed if `finish`, and saved if `save`.
 */
export async function drag(
  page: Page,
  finish: boolean,
  options?: { save?: boolean; comment?: string; down?: number },
): Promise<void> {
  const save = options?.save ?? false;
  const comment = options?.comment ?? 'The tide times could be larger';
  const down = options?.down ?? 0.3;
  const box = (await page.locator('.annotate img').boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.1, box.y + box.height * down);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.85, box.y + box.height * (down + 0.12), { steps: 8 });
  if (finish) {
    await page.mouse.up();
    await page.keyboard.type(comment);
  }
  if (save) {
    await page.keyboard.press('Enter');
  }
}

/**
 * The draft submitted, its receipt over the page; with `refused`, the first of
 * its reviews refused.
 */
export async function submit(page: Page, refused = false): Promise<void> {
  if (refused) {
    await page.route(
      '**/api/submit',
      (route) =>
        route.fulfill({
          status: 500,
          contentType: 'application/json',
          body: '{"error": "the store is locked"}',
        }),
      { times: 1 },
    );
  }
  await page.locator('aside#review button.submit').click();
  await page.waitForSelector('dialog.receipts[open]');
}

/**
 * The draft submitted while the issue of a review sent just before it is under way.
 */
export async function joinReview(page: Page): Promise<void> {
  await page.evaluate(async () => {
    const key = Object.keys(localStorage).find((one) => one.startsWith('lightbox-draft-'))!;
    const [{ batch }] = Object.values(JSON.parse(localStorage.getItem(key)!).images) as Array<{ batch: number }>;
    const request = { command: 'submit', review: { batch, summary: 'The header first.', images: [] } };
    const answer = await fetch('/api/submit', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(request),
    });
    if (!answer.ok) throw new Error(await answer.text());
  });
  await submit(page);
}

/**
 * The review's summary written: in the column where a draft has it there, else
 * started by submitting the review an agent waits on.
 */
export async function summarize(page: Page, summary: string): Promise<void> {
  const folded = page.locator('aside#review details.summary');
  if (!(await folded.isVisible())) {
    await page.locator('.asks button.submit').click();
  } else if ((await folded.getAttribute('open')) === null) {
    await folded.locator('summary').click();
  }
  await folded.locator('textarea').fill(summary);
}

/**
 * The receipt of the first undelivered review the list holds, opened; on a
 * phone, where a card has the window, from the list.
 */
export async function receipt(page: Page): Promise<void> {
  if (await page.locator('.work .back').isVisible()) {
    await page.locator('.work .back').click();
  }
  await page.locator('#reviews button.submitted').first().click();
  await page.waitForSelector('dialog.receipts[open]');
}

/**
 * The list's `fold` unfolded, what it holds read; on a phone, where a card has
 * the window, from the list.
 */
export async function unfold(page: Page, fold: string, row: string): Promise<void> {
  if (await page.locator('.work .back').isVisible()) {
    await page.locator('.work .back').click();
  }
  await page.locator(`.list details.${fold} > summary`).click();
  await page.waitForSelector(`.list details.${fold} ${row}`);
}

/** What is deleted unfolded, and the first picture of it opened. */
export async function deleted(page: Page): Promise<void> {
  await unfold(page, 'gone', 'a.listed');
  await page.locator(".list details.gone a[href*='gone%3A']", { hasText: 'listing-2.png' }).click();
}

/**
 * The picture open looked at, as the desk's script says it once its two seconds
 * are over, and the page loaded again.
 */
export async function look(page: Page): Promise<void> {
  await page.evaluate(async () => {
    const view = await (await fetch('/api/' + location.search)).json();
    const asked = new URLSearchParams(location.search);
    const card = view.open.cards.find(({ key }: { key: string }) => key === asked.get('card'));
    const [picture] = card.steps[Number(asked.get('step')) - 1].states[0].pictures;
    const request = {
      command: 'look',
      image: picture.image,
      version: picture.version.seq,
      at: Math.floor(Date.now() / 1000),
    };
    const answer = await fetch('/api/look', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(request),
    });
    if (!answer.ok) throw new Error(await answer.text());
  });
  await page.reload();
}

// What a person does on a page before it is pictured.
export const ACTIONS: Record<string, (page: Page) => Promise<void>> = {
  drawing: (page) => drag(page, false),
  writing: (page) => drag(page, true),
  saved: (page) => drag(page, true, { save: true }),
  fold: async (page) => {
    if ((page.viewportSize()?.width ?? 0) >= 960) {
      await page.locator('aside#review button.fold').click();
    }
  },
  sheet: async (page) => {
    if ((page.viewportSize()?.width ?? 0) < 960) {
      await page.locator('aside#review button.unsent').click();
    }
  },
  submit: (page) => submit(page),
  join: (page) => joinReview(page),
  'submit-one': (page) => submit(page, true),
  summarize: (page) => summarize(page, 'All of it reads well.'),
  receipt: (page) => receipt(page),
  look: (page) => look(page),
  unfold: (page) => page.locator('.desk details.group > summary').first().click(),
  deleted: (page) => deleted(page),
  judged: (page) => unfold(page, 'judged', 'li'),
  switch: (page) => page.keyboard.press('g'),
  'side-by-side': (page) => page.keyboard.press('b'),
  hold: (page) => page.keyboard.down('h'),
  picker: (page) => page.locator('details.languages > summary').click(),
};

/** Waits until every picture not folded away is loaded. */
export async function loaded(page: Page): Promise<void> {
  await page.waitForFunction(
    '[...document.images].every((image) => image.complete || !image.checkVisibility())',
    undefined,
    { timeout: 20_000 },
  );
}

/**
 * The window made `height` tall, and the page's answer to it drawn, so what is
 * asked of the page next is asked of what it now shows.
 */
export async function resize(page: Page, height: number): Promise<void> {
  const width = page.viewportSize()!.width;
  await page.setViewportSize({ width, height });
  await page.evaluate(FRAMES);
}

/**
 * The window made as tall as the page, every picture on it loaded, lazy ones
 * too. A page is never measured shorter than its window, so each round measures
 * from a reader's window up, and a picture has no height until it loads, so
 * rounds go on until two agree.
 */
export async function whole(page: Page): Promise<void> {
  let before: number | null = null;
  let tall = 0;
  for (let round = 0; round < 10; round++) {
    await resize(page, WINDOW);
    let height = 0;
    tall = await page.evaluate(TALL);
    while (height < tall && tall <= 30_000) {
      height = tall;
      await resize(page, height);
      await loaded(page);
      tall = await page.evaluate(TALL);
    }
    if (height === tall && tall === before) return;
    before = height;
  }
  fail(`pictures: ${page.url()} has no height of its own: ${before} px, then ${tall}`);
}

/**
 * `url` pictured whole at `width`, in `appearance`, every picture on it loaded;
 * `draft`, a review being written, kept in the browser first, and `action`
 * (`ACTIONS`) done on it.
 */
export async function shoot(
  browser: Browser,
  url: string,
  width: number,
  appearance: Appearance,
  draft: Draft | null,
  action: string | null,
  outPath: string,
): Promise<void> {
  const context = await browser.newContext({
    viewport: { width, height: WINDOW },
    colorScheme: appearance,
    timezoneId: 'UTC',
    locale: 'en-GB',
  });
  if (draft !== null) {
    const key = `lightbox-draft-${draft.project}`;
    await context.addInitScript(`localStorage.setItem(${JSON.stringify(key)}, ${JSON.stringify(JSON.stringify(draft))})`);
  }
  const page = await context.newPage();
  // The reader's clock fixed a day past the fixture's last batch, so a page
  // saying how long a picture waited reads the same each run.
  await page.clock.setFixedTime(NOW * 1000);
  await page.goto(url);
  await whole(page);
  if (action !== null) {
    await ACTIONS[action](page);
    // A receipt lies over the window, not the page: pictured as it is in one.
    // One just submitted is of now: its time fixed as every other.
    if (await page.$('dialog[open]')) {
      await page.waitForLoadState('networkidle');
      await page.evaluate((now: number) => {
        for (const time of document.querySelectorAll('time')) {
          if (Number((time as HTMLElement).dataset.epoch) > now) {
            time.textContent = new Date(now * 1000).toLocaleString();
          }
        }
      }, NOW);
      await resize(page, WINDOW);
      await loaded(page);
    } else {
      await whole(page);
    }
  }
  await page.evaluate(FRAMES);
  const across = await page.evaluate(() => document.documentElement.scrollWidth);
  if (across > width) {
    fail(`pictures: ${basename(dirname(outPath))}/${basename(outPath)} scrolls sideways: ${across} px in a ${width} px window`);
  }
  const band = (await page.evaluate(BAND)) as { steps: number; keys: number } | null;
  if (band && band.keys > band.steps) {
    fail(
      `pictures: ${basename(dirname(outPath))}/${basename(outPath)} has key buttons ${band.keys} px tall beside steps of ${band.steps} px`,
    );
  }
  mkdirSync(dirname(outPath), { recursive: true });
  await page.screenshot({ path: outPath, animations: 'disabled', caret: 'hide' });
  await context.close();
}

/**
 * Each page pictured at each width and appearance, with its manifest: `pages`
 * on the store of `fixture`, then the desk of `still`, where all is aligned and
 * nothing new, and of a store with nothing in it.
 */
export async function picture(
  browser: Browser,
  fixture: Fixture,
  still: Fixture,
  pages: PageSpec[],
  out: string,
): Promise<void> {
  // Name the entire run before its first capture. If a later page fails,
  // every picture already on disk still has its screen, state and variants.
  const allPages: PageSpec[] = [
    ...pages,
    ['desk', 'all-aligned', '/', null, 'unfold'],
    ['desk', 'empty', '/', null, null],
  ];
  const images: Record<string, unknown> = {};
  const plan = allPages.map(([screen, state, pagePath, draft, action]) => {
    const shots = [];
    for (const [width, pixels] of Object.entries(WIDTHS)) {
      for (const appearance of APPEARANCES) {
        const name = `${width}-${appearance}/${screen}-${state}.png`;
        images[name] = { screen, state, variants: { width, appearance } };
        shots.push({ pixels, appearance, path: join(out, name) });
      }
    }
    return { screen, state, pagePath, draft, action, shots };
  });
  mkdirSync(out, { recursive: true });
  writeFileSync(
    join(out, 'lightbox.json'),
    JSON.stringify({ kind: 'lightbox.manifest', version: 1, images }, null, 1),
  );

  const emptyEnv: EnvMap = { ...fixture.env, LIGHTBOX_DB: join(fixture.scratch, 'empty', 'lightbox.db') };
  const served = await Served.start(fixture, fixture.env);
  const bare = await Served.start(fixture, emptyEnv);
  const quiet = await Served.start(still, still.env);
  try {
    await measured(served.url);
    const elsewhere: Record<string, Served> = { empty: bare, 'all-aligned': quiet };
    for (const { screen, state, pagePath, draft, action, shots } of plan) {
      fixture.run(['languages', ...(CHOSEN[state] ?? ['--every'])]);
      const [shown, shade] = SWITCHED[state] ?? ['wide', 'light'];
      fixture.run([
        'display',
        '--width',
        shown,
        '--appearance',
        shade,
        '--language',
        state === 'in-chinese' ? 'zh' : 'en',
      ]);
      for (const { pixels, appearance, path } of shots) {
        const capture = (server: Served) =>
          shoot(browser, server.url + pagePath, pixels, appearance, draft, action, path);
        if (screen === 'receipt' || action === 'look') {
          // Each write starts from the same store and affects no other page.
          await fixture.copied(capture);
        } else {
          await capture(elsewhere[state] ?? served);
        }
      }
    }
  } finally {
    await quiet.close();
    await bare.close();
    await served.close();
  }
}

/**
 * An invented web app's page, as fixed HTML: a lighthouse keeper's log. In
 * round 2 the front page names a new night, and the archive's ground is a shade
 * darker, past no eye's notice (ADR 0020).
 */
export function webPage(screen: string, appearance: Appearance, round: number): string {
  const nights = [
    '4 November: fog from the west, the horn sounded until six',
    '3 November: a clear night, two ships north',
    '2 November: lamp cleaned, wick trimmed',
  ];
  let body: string;
  if (screen === 'front') {
    const rows = [...(round === 2 ? ['5 November: gale, a trawler sheltered in the bay'] : []), ...nights];
    body = "<h1>The keeper's log</h1>" + rows.map((row) => `<p class=row>${row}</p>`).join('');
  } else if (screen === 'archive') {
    body = '<h1>Archive</h1>' + [2026, 2025, 2024].map((year) => `<p class=row>${year}: twelve months</p>`).join('');
  } else {
    body = `<h1>${nights[0].split(':')[0]}</h1><p>${nights[0].split(': ')[1]}.</p>`;
  }
  let ground = screen === 'archive' && round === 2 ? '#f6f3ec' : '#f7f4ed';
  let ink = '#2a2620';
  let bar = '#2a2620';
  let rule = '#d8d1c2';
  if (appearance === 'dark') {
    ground = ground === '#f7f4ed' ? '#1d1a16' : '#1e1b17';
    ink = '#ece5d8';
    bar = '#3a342b';
    rule = '#4a4338';
  }
  return `<!doctype html><html><head><meta charset=utf-8><style>
body { margin:0; font: 17px/1.5 Georgia, serif; background:${ground}; color:${ink}; }
nav { padding: 18px 48px; background:${bar}; color:#f7f4ed; font: 600 15px system-ui, sans-serif; }
main { max-width: 760px; margin: 48px auto; padding: 0 16px; }
h1 { font-size: 40px; margin: 0 0 24px; }
.row { padding: 14px 0; border-bottom: 1px solid ${rule}; margin: 0; }
</style></head><body><nav>Lantern · Log · Archive · Search</nav><main>${body}</main></body></html>`;
}

/** An invented chart app's page, as fixed HTML; round 2 says one line more. */
export function chartPage(screen: string, state: string, round: number): string {
  const name = capitalize(state);
  const of = capitalize(screen);
  const rows = ['North channel', 'South channel'];
  const more = round === 2 ? [state === 'chart-sent' ? 'Sent to the second mate' : '12 m at low water'] : [];
  return `<!doctype html><html><head><meta charset=utf-8><style>
body { margin:0; font: 18px/1.5 system-ui, sans-serif; background:#eef3f1; color:#16302b; }
main { max-width: 760px; margin: 72px auto; }
h1 { font-size: 40px; margin: 0 0 24px; }
p { margin: 0 0 12px; padding: 16px; background:#fff; border-radius: 8px; }
</style></head><body><main><small>${of}</small><h1>${name}</h1>${[...more, ...rows].map((row) => `<p>${row}</p>`).join('')}</main></body></html>`;
}

/**
 * An invented tide app's screen, as fixed HTML: what a render test of some app
 * would picture, for the pages to show.
 */
export function appScreen(
  screen: string,
  state: string,
  language: string,
  appearance: Appearance,
  round: number,
): string {
  const ja = language === 'ja';
  const wordsByScreen: Record<string, [string, string]> = {
    home: [ja ? 'ホーム' : 'Harbor', ja ? '次の満潮' : 'Next high water'],
    tides: [ja ? '潮汐' : 'Tides', ja ? '今日' : 'Today'],
    settings: [ja ? '設定' : 'Settings', ja ? '通知' : 'Alerts'],
  };
  const words = wordsByScreen[screen];
  const dark = appearance === 'dark';
  const [ground, ink, card, accent] = dark
    ? ['#0e2233', '#e6eef5', '#17344d', '#5ec2c6']
    : ['#f2f6f9', '#0e2233', '#ffffff', '#137a83'];
  let body: string;
  if (state === 'start') {
    body = `<div class=hero>${ja ? '港へようこそ' : 'Welcome aboard'}</div><button>${ja ? 'サインイン' : 'Sign in'}</button>`;
  } else if (state === 'empty') {
    body = `<p class=quiet>${ja ? '潮汐データがありません' : 'No tides for this harbour yet'}</p>`;
  } else if (screen === 'settings') {
    body = ['Low water', 'High water', 'Storm']
      .map((name, n) => `<div class=row>${name}<span>${n === 0 || (n === 1 && round === 3) ? 'ON' : ''}</span></div>`)
      .join('');
  } else {
    const rows = ['06:12  4.1 m', '12:30  0.8 m', '18:41  4.3 m', '00:55  0.6 m'].slice(0, 2 + round);
    const name = round < 3 ? 'Port Isaac' : 'Isaac';
    const header = screen === 'home' ? `<div class=card><b>${name}</b><br>${words[1]} 18:41</div>` : '';
    const gap = `<div style='height:${round === 2 ? 120 : 24}px'></div>`;
    body = header + gap + rows.map((row) => `<div class=row>${row}</div>`).join('');
  }
  return `<!doctype html><html><head><meta charset=utf-8><style>
body { margin:0; font: 15px/1.4 -apple-system, sans-serif; background:${ground}; color:${ink}; }
header { padding: 18px 16px 10px; font-weight: 700; font-size: 22px; }
.card { margin: 0 16px; padding: 16px; border-radius: 14px; background:${card}; }
.row { margin: 8px 16px; padding: 12px 14px; border-radius: 10px; background:${card}; display:flex; justify-content:space-between; }
.hero { margin: 120px 16px 24px; font-size: 28px; font-weight: 700; color:${accent}; }
button { margin: 0 16px; width: calc(100% - 32px); padding: 12px; border: 0; border-radius: 10px; background:${accent}; color:${ground}; font: inherit; }
.quiet { margin: 160px 16px; text-align: center; opacity: .6; }
</style></head><body><header>${words[0]}</header>${body}</body></html>`;
}

async function main(): Promise<void> {
  const { values } = parseArgs({
    options: {
      binary: { type: 'string', default: 'target/debug/lightbox' },
      out: { type: 'string', default: 'pictures/out' },
    },
  });
  const binary = resolve(values.binary!);
  const out = resolve(values.out!);
  if (!existsSync(binary) || !statSync(binary).isFile()) {
    fail(`pictures: no binary at ${binary}: cargo build -p lightbox --features local,serve,remote`);
  }
  const { chromium } = await loadPlaywright();
  const pageCount = await place(async (scratch) => {
    // No tile painted before its pictures are decoded: Chromium else shows a
    // large one blank, loaded or not, and paints it later.
    const browser = await chromium.launch({ args: ['--disable-checker-imaging'] });
    try {
      const fixture = new Fixture(scratch, binary, browser);
      const pages = await fixture.build();
      // Seen before they changed: the change is outlined, and enlarged.
      fixture.looked(COMPASS, { tides: 1, warnings: 1, welcome: 1 }, 'shots');
      fixture.looked(LANTERN, {
        'wide-light/front-latest': 1,
        'wide-light/archive-years': 1,
        'narrow-light/front-latest': 1,
        'narrow-dark/front-latest': 1,
      });
      const stillDir = join(scratch, 'still');
      mkdirSync(stillDir, { recursive: true });
      const still = new Fixture(stillDir, binary, browser);
      await still.still();
      rmSync(out, { recursive: true, force: true });
      await picture(browser, fixture, still, pages, out);
      return pages.length;
    } finally {
      await browser.close();
    }
  });
  keep(out);
  process.stdout.write(`${JSON.stringify({ pictures: out, pages: pageCount })}\n`);
}

if (isMain(import.meta.url)) {
  await main();
}
