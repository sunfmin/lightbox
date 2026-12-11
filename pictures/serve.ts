/**
 * lightbox served on the fixture store `pictures.ts` pictures, for a browser to
 * walk its pages: `qa/up.sh <port>` runs it, for `trot-cli replay`.
 *
 *     node pictures/serve.ts <port> [--binary <path>] [--kept ~/.cache/lightbox-qa]
 *
 * Each server has a temporary directory of its own, removed once it is stopped:
 * a copy of the binary, and a copy of the fixture. So several run at once, and
 * what is done in one is seen in no other. Without `--binary` it builds this
 * tree's.
 *
 * The fixture is drawn in a browser once and kept under `--kept`, named by what
 * it was made from, the binary and the scripts here: another of either draws
 * another. The last `KEPT` used stay.
 *
 * Since the ledger project's review went undelivered, the stand-in tracker has
 * come to list its checkout: delivered again, it becomes an issue. Each batch
 * names its worktree under `/fixtures`, not the directory it was drawn in, so
 * the pages read the same each run. `kept.ts` and `stop.ts` test it.
 */
import { type ChildProcess, spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  copyFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  realpathSync,
  renameSync,
  rmSync,
  statSync,
  unlinkSync,
  utimesSync,
  writeFileSync,
} from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

import { releaseAllLocks, tryLock, withLock } from './lock.ts';
import { environment, fail, Fixture, isMain, loadPlaywright } from './pictures.ts';

const HERE = dirname(realpathSync(fileURLToPath(import.meta.url)));

// How many fixtures stay, the last used first, at some 4 MB each: worktrees
// beside each other have each their own binary.
const KEPT = 8;

// Scripts in `HERE` that participate in building/serving the fixture.
const DRAWING_SCRIPTS = ['lock.ts', 'pictures.ts', 'serve.ts'];

function lockOf(kept: string): string {
  return `${kept}.lock`;
}

function partOf(kept: string): string {
  return `${kept}.part`;
}

function sha256File(filePath: string): Buffer {
  return createHash('sha256').update(readFileSync(filePath)).digest();
}

/**
 * A name for what a fixture is made from: `binary`, and each script of this
 * directory this run loads.
 */
function madeFrom(binary: string): string {
  const whole = createHash('sha256');
  const inputs = [binary, ...DRAWING_SCRIPTS.map((name) => join(HERE, name)).filter((p) => existsSync(p)).sort()];
  for (const filePath of inputs) {
    whole.update(sha256File(filePath));
  }
  return whole.digest('hex').slice(0, 16);
}

/**
 * This tree's `lightbox`, built and copied to `to`. `cargo build` puts a new
 * file in place with nothing to build, and `serve` ends once the file it runs
 * from is another, so no server runs from cargo's; and one start at a time
 * builds and copies, so none copies a file being written.
 */
async function build(to: string): Promise<void> {
  const tree = dirname(HERE);
  const targetDir = process.env.CARGO_TARGET_DIR ? resolve(tree, process.env.CARGO_TARGET_DIR) : join(tree, 'target');
  mkdirSync(targetDir, { recursive: true });
  await withLock(join(targetDir, '.lightbox-build.lock'), () => {
    const done = spawnSync(
      'cargo',
      ['build', '--quiet', '-p', 'lightbox', '--features', 'local,serve,remote'],
      { cwd: tree, stdio: 'inherit' },
    );
    if (done.status !== 0) {
      fail(`serve: cargo build exited with ${done.status ?? 1}`);
    }
    copyFileSync(join(targetDir, 'debug', 'lightbox'), to);
  });
}

/** The fixture, drawn and filled by `binary` in the empty directory `at`. */
async function draw(at: string, binary: string): Promise<void> {
  const { chromium } = await loadPlaywright();
  const browser = await chromium.launch();
  const fixture = new Fixture(at, binary, browser);
  try {
    await fixture.build();
  } finally {
    await browser.close();
  }
  const db = new DatabaseSync(fixture.env.LIGHTBOX_DB);
  try {
    db.prepare("UPDATE batches SET worktree = replace(worktree, ?, '/fixtures')").run(at);
  } finally {
    db.close();
  }
}

/**
 * Every fixture under `root` removed but the `KEPT` last used and those a start
 * has now, and what a killed start left of one with it.
 */
function clear(root: string): void {
  const used = (lockPath: string): number => {
    try {
      return statSync(lockPath).mtimeMs;
    } catch {
      // Cleared by a start beside this one.
      return 0;
    }
  };
  const locks = readdirSync(root)
    .filter((name) => name.endsWith('.lock'))
    .map((name) => join(root, name))
    .sort((a, b) => used(b) - used(a))
    .slice(KEPT);

  for (const lockPath of locks) {
    const handle = tryLock(lockPath);
    if (handle === null) continue;
    try {
      const kept = lockPath.slice(0, -'.lock'.length);
      rmSync(kept, { recursive: true, force: true });
      rmSync(partOf(kept), { recursive: true, force: true });
      try {
        unlinkSync(lockPath);
      } catch {
        // Already removed.
      }
    } finally {
      handle.release();
    }
  }
}

/**
 * The fixture `binary` fills, copied to `to` from the one kept under `root`,
 * drawn first where none is. It is drawn beside its place and moved there
 * whole, its lock held: a start beside this one waits, then copies.
 */
async function copyFixture(root: string, binary: string, to: string): Promise<void> {
  mkdirSync(root, { recursive: true });
  const kept = join(root, madeFrom(binary));
  const lockPath = lockOf(kept);
  await withLock(lockPath, async () => {
    const now = new Date();
    utimesSync(lockPath, now, now);
    if (!existsSync(kept) || !statSync(kept).isDirectory()) {
      process.stderr.write(`serve: drawing the fixture, to keep it at ${kept}\n`);
      const part = partOf(kept);
      rmSync(part, { recursive: true, force: true });
      mkdirSync(part, { recursive: true });
      try {
        await draw(part, binary);
        renameSync(part, kept);
      } finally {
        rmSync(part, { recursive: true, force: true });
      }
    }
    cpSync(kept, to, { recursive: true });
  });
  const checkouts = ['harbor', 'ledger'].map((name) => ({ name, path: join(to, name), base: 'main' }));
  writeFileSync(join(to, 'checkouts.json'), JSON.stringify(checkouts));
  clear(root);
}

async function main(): Promise<void> {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: {
      binary: { type: 'string' },
      kept: { type: 'string', default: join(homedir(), '.cache', 'lightbox-qa') },
    },
  });
  if (positionals.length !== 1 || !/^\d+$/.test(positionals[0])) {
    fail(`usage: node pictures/${basename(fileURLToPath(import.meta.url))} <port> [--binary <path>] [--kept <dir>]`);
  }
  const port = Number.parseInt(positionals[0], 10);
  const scratch = realpathSync(mkdtempSync(join(tmpdir(), 'lightbox-qa-')));

  let child: ChildProcess | null = null;
  let stopping = false;

  const shutdown = (): void => {
    if (stopping) return;
    stopping = true;
    const finish = (): void => {
      releaseAllLocks();
      rmSync(scratch, { recursive: true, force: true });
      process.exit(0);
    };
    if (child && child.exitCode === null && child.signalCode === null) {
      child.once('exit', finish);
      child.kill('SIGTERM');
    } else {
      finish();
    }
  };

  process.on('SIGTERM', shutdown);
  process.on('SIGINT', shutdown);

  try {
    const binary = join(scratch, 'lightbox');
    const fixture = join(scratch, 'fixture');
    if (values.binary) {
      copyFileSync(resolve(values.binary), binary);
    } else {
      await build(binary);
    }
    if (stopping) return;
    await copyFixture(resolve(values.kept!), binary, fixture);
    if (stopping) return;

    child = spawn(binary, ['serve', '--listen', `127.0.0.1:${port}`], {
      env: environment(fixture),
      stdio: 'inherit',
    });

    const exitCode = await new Promise<number>((resolveExit, rejectExit) => {
      child!.once('error', rejectExit);
      child!.once('exit', (code) => resolveExit(code ?? 0));
    });

    if (!stopping) {
      rmSync(scratch, { recursive: true, force: true });
      process.exit(exitCode);
    }
  } catch (error) {
    releaseAllLocks();
    rmSync(scratch, { recursive: true, force: true });
    throw error;
  }
}

if (isMain(import.meta.url)) {
  await main();
}
