/**
 * `qa/up.sh`'s server, stopped: tests that it ends, and leaves nothing but the
 * fixture it keeps.
 *
 *     node pictures/stop.ts
 *
 * It starts `pictures/serve.ts` as `qa/up.sh` does, its temporary directory and
 * its kept fixtures in a place of the test's, and, once its pages answer, sends
 * SIGTERM twice to `serve.ts` (as a wrapper forwarding a signal or `pkill -f`
 * does). Both `serve.ts` and the `lightbox` it started must end within ten
 * seconds, the temporary store and binary removed, and one whole fixture kept.
 * It prints one JSON object and exits 1 when they do not. Like pictures.ts it
 * is not in `./gate.sh`: the store is drawn in a browser.
 */
import { type ChildProcess, spawn, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readdirSync, realpathSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { basename, extname, join } from 'node:path';

import { isAlive } from './lock.ts';
import { fail, isMain } from './pictures.ts';

/** The processes `pid` started, and theirs. */
export function under(pid: number): number[] {
  const done = spawnSync('pgrep', ['-P', String(pid)], { encoding: 'utf8' });
  const children = (done.stdout ?? '')
    .trim()
    .split(/\s+/)
    .filter(Boolean)
    .map((s) => Number.parseInt(s, 10))
    .filter((n) => Number.isInteger(n) && n > 0);
  const all: number[] = [];
  for (const child of children) {
    all.push(child, ...under(child));
  }
  return all;
}

function freePort(): Promise<number> {
  return new Promise((resolvePort, rejectPort) => {
    const server = createServer();
    server.once('error', rejectPort);
    server.listen(0, '127.0.0.1', () => {
      const address = server.address();
      if (!address || typeof address === 'string') {
        server.close();
        rejectPort(new Error('could not allocate loopback port'));
        return;
      }
      const { port } = address;
      server.close(() => resolvePort(port));
    });
  });
}

export interface UpOptions {
  args?: string[];
  script?: string;
  env?: Record<string, string>;
}

/**
 * `serve.ts` started on a free port, its temporary directory `at/tmp` and its
 * kept fixtures `at/kept`; killed on leaving, if it did not end.
 */
export class Up {
  url: string;
  tmp: string;
  kept: string;
  started: number[];
  server: ChildProcess;
  private stderrChunks: string[];
  private exited: Promise<void>;
  private done: boolean;

  private constructor(
    url: string,
    tmp: string,
    kept: string,
    server: ChildProcess,
    stderrChunks: string[],
  ) {
    this.url = url;
    this.tmp = tmp;
    this.kept = kept;
    this.started = [];
    this.server = server;
    this.stderrChunks = stderrChunks;
    this.done = false;
    this.exited = new Promise((resolveExit) => {
      server.once('exit', () => {
        this.done = true;
        resolveExit();
      });
    });
  }

  static async start(at: string, options?: UpOptions): Promise<Up> {
    const port = await freePort();
    const url = `http://127.0.0.1:${port}`;
    const tmp = join(at, 'tmp');
    const kept = join(at, 'kept');
    mkdirSync(tmp, { recursive: true });
    const script = options?.script ?? 'pictures/serve.ts';
    const args = options?.args ?? [];
    const stderrChunks: string[] = [];
    const server = spawn(process.execPath, [script, String(port), '--kept', kept, ...args], {
      env: { ...process.env, TMPDIR: tmp, ...(options?.env ?? {}) },
      stdio: ['ignore', 'ignore', 'pipe'],
    });
    server.stderr?.setEncoding('utf8');
    server.stderr?.on('data', (chunk: string) => stderrChunks.push(chunk));
    return new Up(url, tmp, kept, server, stderrChunks);
  }

  /** What it wrote on stderr so far. */
  said(): string {
    return this.stderrChunks.join('');
  }

  /** Returns once its pages answer; ends the test when they do not. */
  async answered(): Promise<void> {
    const deadline = Date.now() + 300_000;
    while (true) {
      try {
        const res = await fetch(this.url);
        await res.arrayBuffer();
        break;
      } catch {
        if (this.done || Date.now() > deadline) {
          const stem = basename(process.argv[1] ?? 'stop', '.ts');
          fail(`${stem}: the server did not come up: ${this.said()}`);
        }
        await new Promise((r) => setTimeout(r, 100));
      }
    }
    this.started = this.server.pid ? under(this.server.pid) : [];
  }

  /** Stops it, and answers the processes alive ten seconds later. */
  async stop(): Promise<number[]> {
    const pid = this.server.pid;
    if (pid) {
      try {
        process.kill(pid, 'SIGTERM');
      } catch {
        // Already exited.
      }
      // Send a second SIGTERM immediately, matching a wrapper forwarding the signal.
      try {
        process.kill(pid, 'SIGTERM');
      } catch {
        // Already exited.
      }
    }
    const deadline = Date.now() + 10_000;
    while (Date.now() < deadline && (!this.done || this.started.some(isAlive))) {
      await new Promise((r) => setTimeout(r, 100));
    }
    return this.started.filter(isAlive);
  }

  async close(): Promise<void> {
    const pid = this.server.pid;
    const all = new Set<number>([...this.started, ...(pid ? under(pid) : []), ...(pid ? [pid] : [])]);
    for (const p of all) {
      if (isAlive(p)) {
        try {
          process.kill(p, 'SIGKILL');
        } catch {
          // Already exited.
        }
      }
    }
    await this.exited;
  }
}

async function main(): Promise<void> {
  const scratch = realpathSync(mkdtempSync(join(tmpdir(), 'lightbox-stop-')));
  let left: number[] = [];
  let stores: string[] = [];
  let kept: string[] = [];
  try {
    const up = await Up.start(scratch);
    try {
      await up.answered();
      left = await up.stop();
      stores = readdirSync(up.tmp).filter((name) => name.startsWith('lightbox-qa-'));
      // The fixture, and the lock beside it.
      kept = readdirSync(up.kept)
        .map((name) => extname(name))
        .sort();
    } finally {
      await up.close();
    }
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
  const ok = left.length === 0 && stores.length === 0 && JSON.stringify(kept) === JSON.stringify(['', '.lock']);
  process.stdout.write(
    `${JSON.stringify({ stopped: left.length === 0, processes_left: left.length, stores_left: stores.length, kept })}\n`,
  );
  process.exit(ok ? 0 : 1);
}

if (isMain(import.meta.url)) {
  await main();
}
