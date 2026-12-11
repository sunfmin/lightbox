/**
 * `qa/up.sh`'s servers, beside each other and one after another: tests that the
 * fixture is drawn once for what it is made from, and that each has its own.
 *
 *     node pictures/kept.ts
 *
 * It starts `pictures/serve.ts` as `qa/up.sh` does, its kept fixtures in a place
 * of the test's, and checks:
 *
 * - two started at once with none kept both answer, one of them having drawn
 *   the fixture;
 * - a third answers with no browser to draw in;
 * - a review submitted to the first is in neither the second nor the third:
 *   each files its own, the same review and issue number, and names only its
 *   own files;
 * - the kept fixture is as it was, to the byte;
 * - a changed binary draws another, and so does a changed drawing script;
 * - of many kept, the least lately used are cleared, those in use are not.
 *
 * It prints one JSON object and exits 1 on the first check that fails. Like
 * pictures.ts it is not in `./gate.sh`: the store is drawn in a browser.
 */
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  appendFileSync,
  copyFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  statSync,
  utimesSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { extname, join, relative, resolve, sep } from 'node:path';

import { withLock } from './lock.ts';
import { fail, isMain } from './pictures.ts';
import { Up } from './stop.ts';

const BINARY = resolve('target/debug/lightbox');

function check(holds: boolean, what: string): void {
  if (!holds) {
    fail(`kept: not so: ${what}`);
  }
}

function drew(up: Up): number {
  return up.said().split('serve: drawing the fixture').length - 1;
}

/** The answer of a `lightbox` command run on the server `up`. */
function lightbox(up: Up, args: string[], stdin = ''): any {
  const done = spawnSync(BINARY, [...args, '--server', up.url], {
    input: stdin,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  });
  check(done.status === 0, `lightbox ${JSON.stringify(args)} answers: ${done.stdout ?? ''}${done.stderr ?? ''}`);
  return JSON.parse(done.stdout);
}

function submit(up: Up, summary: string): any {
  return lightbox(
    up,
    ['submit', '-'],
    JSON.stringify({
      kind: 'lightbox.review',
      version: 1,
      batch: null,
      summary,
      images: [{ image: 1, version: 1, verdict: 'needs_change', comments: [] }],
    }),
  );
}

/** Each file under `at`, and what it holds. */
function contents(at: string): Record<string, string> {
  const result: Record<string, string> = {};
  const walk = (dir: string): void => {
    for (const entry of readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
      const full = join(dir, entry.name);
      if (entry.isDirectory()) {
        walk(full);
      } else if (entry.isFile()) {
        result[relative(at, full)] = createHash('sha256').update(readFileSync(full)).digest('hex');
      }
    }
  };
  walk(at);
  return result;
}

function isInside(parent: string, child: string): boolean {
  const rel = relative(parent, child);
  return rel !== '' && !rel.startsWith('..') && !rel.startsWith(sep);
}

async function main(): Promise<void> {
  const at = realpathSync(mkdtempSync(join(tmpdir(), 'lightbox-kept-')));
  try {
    let before: Record<string, string> = {};
    const [first, second] = await Promise.all([Up.start(at), Up.start(at)]);
    try {
      await Promise.all([first.answered(), second.answered()]);
      check(drew(first) + drew(second) === 1, 'two at once draw one fixture');
      before = contents(first.kept);
      check(Object.keys(before).length > 2, 'the fixture is kept');
      const sent = submit(first, 'Said to the first');
      check(sent.delivery.state === 'delivered', `the first files an issue: ${JSON.stringify(sent)}`);

      const third = await Up.start(at, { env: { PLAYWRIGHT_BROWSERS_PATH: join(at, 'no-browser') } });
      try {
        await third.answered();
        check(drew(third) === 0, 'a third draws nothing');
        const stores = new Set<string>();
        for (const [name, up] of [
          ['second', second],
          ['third', third],
        ] as const) {
          check(
            JSON.stringify(submit(up, `Said to the ${name}`)) === JSON.stringify(sent),
            `the ${name} files as if alone`,
          );
        }
        for (const [name, up] of [
          ['first', first],
          ['second', second],
          ['third', third],
        ] as const) {
          const feedback = lightbox(up, ['feedback']);
          const said = feedback.summaries
            .map((one: any) => one.summary as string)
            .filter((s: string) => s.startsWith('Said to'));
          check(
            JSON.stringify(said) === JSON.stringify([`Said to the ${name}`]),
            `the ${name} has its own review alone: ${JSON.stringify(said)}`,
          );
          const files: string[] = feedback.feedback.map((one: any) => one.file);
          check(
            files.length > 0 &&
              files.every((file) => existsSync(file) && statSync(file).isFile() && isInside(up.tmp, file)),
            `the ${name} names files of a copy: ${JSON.stringify(files)}`,
          );
          for (const file of files) {
            stores.add(relative(up.tmp, file).split(sep)[0]);
          }
        }
        check(stores.size === 3, `each has a store of its own: ${JSON.stringify([...stores])}`);
        for (const up of [first, second, third]) {
          check((await up.stop()).length === 0, 'each stops');
        }
      } finally {
        await third.close();
      }
    } finally {
      await Promise.all([first.close(), second.close()]);
    }
    check(
      JSON.stringify(contents(join(at, 'kept'))) === JSON.stringify(before),
      'the kept fixture is as it was',
    );

    // More bytes at its end: another binary, that runs the same.
    const changed = join(at, 'lightbox');
    copyFileSync(BINARY, changed);
    appendFileSync(changed, Buffer.from('changed'));

    const scripts = join(at, 'pictures');
    cpSync('pictures', scripts, {
      recursive: true,
      filter: (src) => !src.endsWith('/out') && !src.endsWith('/node_modules'),
    });
    appendFileSync(join(scripts, 'pictures.ts'), '// changed\n');

    const cases: Array<[string, string, string]> = [
      ['binary', changed, 'pictures/serve.ts'],
      ['drawing script', BINARY, join(scripts, 'serve.ts')],
    ];
    for (const [what, binaryArg, script] of cases) {
      const up = await Up.start(at, { args: ['--binary', binaryArg], script });
      try {
        await up.answered();
        check(drew(up) === 1, `a changed ${what} draws the fixture anew`);
        await up.stop();
      } finally {
        await up.close();
      }
    }

    // Twenty older ones, the oldest of them a start's now.
    for (let n = 0; n < 20; n++) {
      mkdirSync(join(at, 'kept', `old-${n}`), { recursive: true });
      const lockFile = join(at, 'kept', `old-${n}.lock`);
      writeFileSync(lockFile, '');
      utimesSync(lockFile, n, n);
    }
    await withLock(join(at, 'kept', 'old-0.lock'), async () => {
      const up = await Up.start(at, { args: ['--binary', BINARY] });
      try {
        await up.answered();
        check(drew(up) === 0, 'the first fixture is still kept');
        await up.stop();
      } finally {
        await up.close();
      }
    });
    const kept = readdirSync(join(at, 'kept')).filter((name) => extname(name) === '');
    const old = kept.filter((name) => name.startsWith('old-')).sort();
    const expectedOld = ['old-0', ...Array.from({ length: 5 }, (_, i) => `old-${15 + i}`)].sort();
    check(
      JSON.stringify(old) === JSON.stringify(expectedOld) && kept.length === 9,
      `the eight last used and the one in use stay: ${JSON.stringify(kept.sort())}`,
    );
  } finally {
    rmSync(at, { recursive: true, force: true });
  }
  process.stdout.write(`${JSON.stringify({ kept: 'as it should be' })}\n`);
}

if (isMain(import.meta.url)) {
  await main();
}
