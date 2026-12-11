// Cross-process file lock for fixture building and caching.
// Keeps `lockPath` itself on disk so its mtime records last use; mutual
// exclusion is held via an atomic hard-linked sibling `<lockPath>.held`
// carrying the owner's PID for stale-lock recovery.
import {
  closeSync,
  linkSync,
  mkdirSync,
  openSync,
  readFileSync,
  unlinkSync,
  writeFileSync,
} from 'node:fs';
import { dirname } from 'node:path';

export interface LockHandle {
  release(): void;
}

const activeLocks = new Set<LockHandle>();
let tempSeq = 0;

export function isAlive(pid: number): boolean {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return (error as NodeJS.ErrnoException).code === 'EPERM';
  }
}

export function releaseAllLocks(): void {
  for (const handle of [...activeLocks]) {
    handle.release();
  }
}

function tryBreakStale(heldPath: string): boolean {
  let content: string;
  try {
    content = readFileSync(heldPath, 'utf8').trim();
  } catch {
    return true;
  }
  const pid = Number.parseInt(content, 10);
  if (!Number.isInteger(pid) || pid <= 0 || isAlive(pid)) {
    return false;
  }
  try {
    unlinkSync(heldPath);
    return true;
  } catch (error) {
    return (error as NodeJS.ErrnoException).code === 'ENOENT';
  }
}

export function tryLock(lockPath: string): LockHandle | null {
  mkdirSync(dirname(lockPath), { recursive: true });
  const heldPath = `${lockPath}.held`;

  for (let attempt = 0; attempt < 2; attempt++) {
    const tmpPath = `${lockPath}.tmp.${process.pid}.${++tempSeq}`;
    try {
      writeFileSync(tmpPath, `${process.pid}\n`);
      linkSync(tmpPath, heldPath);
    } catch (error) {
      const code = (error as NodeJS.ErrnoException).code;
      if (code === 'EEXIST') {
        if (attempt === 0 && tryBreakStale(heldPath)) continue;
        return null;
      }
      throw error;
    } finally {
      try {
        unlinkSync(tmpPath);
      } catch {
        // Already removed.
      }
    }

    // Ensure the marker file itself exists so callers can stat/utimes it.
    closeSync(openSync(lockPath, 'a'));

    let released = false;
    const handle: LockHandle = {
      release() {
        if (released) return;
        released = true;
        activeLocks.delete(handle);
        try {
          unlinkSync(heldPath);
        } catch {
          // Already removed.
        }
      },
    };
    activeLocks.add(handle);
    return handle;
  }
  return null;
}

export async function withLock<T>(
  lockPath: string,
  fn: () => Promise<T> | T,
  options?: { onWait?: () => void },
): Promise<T> {
  let handle = tryLock(lockPath);
  if (handle === null) {
    options?.onWait?.();
    while (handle === null) {
      await new Promise((resolve) => setTimeout(resolve, 25));
      handle = tryLock(lockPath);
    }
  }
  try {
    return await fn();
  } finally {
    handle.release();
  }
}
