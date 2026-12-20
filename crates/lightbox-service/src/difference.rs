//! How much each version a page shows differs from its baseline
//! (`lightbox_core::difference`, ADR 0020): measured once from the two
//! blobs, apart from the page, and kept in `differences/` beside the
//! store, a cache: deleted, it is measured again.
//!
//! A view carries what is kept. In `serve`, what is not yet kept is queued
//! on a single bounded background worker after the view is read, so no page
//! waits on it and concurrent requests never fan out; a claim beside each
//! pair being measured keeps another process from measuring it too.
//! Short-lived CLI processes attach no worker, so exiting never strands a
//! claim.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use agent_cli_runtime::Refusal;
use lightbox_core::alignment::differs;
use lightbox_core::difference::{Difference, Pixels, measure};
use lightbox_core::view::{Compared, Version};

use crate::{Process, Read, beside, blobs, stored, thumbnail};

/// A claim older than this was left by a measure that died: a pair is
/// measured in well under a second.
const ABANDONED: Duration = Duration::from_secs(120);

/// The most pairs queued for background measurement at once; any beyond it
/// are queued when next shown.
const QUEUE_LIMIT: usize = 4096;

/// One pair queued for background measurement: its blobs dir, cache dir, and pair.
type Job = (PathBuf, PathBuf, (String, String));

/// What the worker thread and its callers share: FIFO queue, in-flight/queued
/// set for deduplication, and whether the worker is closed.
struct Queue {
    state: Mutex<(VecDeque<Job>, HashSet<Job>, bool)>,
    wake: Condvar,
}

/// Owns the one background worker thread and stops it cleanly on drop or
/// [`Worker::stop`].
struct WorkerInner {
    queue: Arc<Queue>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

/// A bounded, single-thread background worker for measuring picture
/// differences in `serve`. Clones share the same queue and thread.
#[derive(Clone)]
pub(crate) struct Worker(Arc<WorkerInner>);

impl std::fmt::Debug for Worker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Worker(..)")
    }
}

impl Worker {
    /// Starts one background worker thread that runs [`measured`] per pair.
    pub(crate) fn new() -> Self {
        Self::with(run_measured)
    }

    /// Starts one background worker thread running `measure` per pair.
    fn with(measure: fn(&Path, &Path, &(String, String))) -> Self {
        let queue = Arc::new(Queue {
            state: Mutex::new((VecDeque::new(), HashSet::new(), false)),
            wake: Condvar::new(),
        });
        let shared = Arc::clone(&queue);
        let thread = std::thread::spawn(move || work(&shared, measure));
        Worker(Arc::new(WorkerInner {
            queue,
            thread: Mutex::new(Some(thread)),
        }))
    }

    /// Enqueues `pairs` for background measurement, skipping any already
    /// queued, in-flight, or past [`QUEUE_LIMIT`].
    fn enqueue(&self, blobs: PathBuf, kept: PathBuf, pairs: Vec<(String, String)>) {
        let mut state = self.0.queue.state.lock().unwrap_or_else(|e| e.into_inner());
        let (queue, pending, closed) = &mut *state;
        if *closed {
            return;
        }
        for pair in pairs {
            if queue.len() >= QUEUE_LIMIT {
                break;
            }
            let job = (blobs.clone(), kept.clone(), pair);
            if pending.insert(job.clone()) {
                queue.push_back(job);
            }
        }
        self.0.queue.wake.notify_one();
    }

    /// Discards unstarted jobs, wakes the worker to exit, and waits for any
    /// in-flight measurement to remove its claim.
    pub(crate) fn stop(&self) {
        self.0.shutdown();
    }
}

impl WorkerInner {
    /// Marks the queue closed, discards unstarted jobs, wakes the worker
    /// thread, and joins it.
    fn shutdown(&self) {
        {
            let mut state = self.queue.state.lock().unwrap_or_else(|e| e.into_inner());
            let (queue, pending, closed) = &mut *state;
            *closed = true;
            while let Some(job) = queue.pop_front() {
                pending.remove(&job);
            }
            self.queue.wake.notify_all();
        }
        let handle = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }
}

impl Drop for WorkerInner {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Measures one queued pair, ignoring a storage error so it is retried next time.
fn run_measured(blobs: &Path, kept: &Path, pair: &(String, String)) {
    // Not measured (a full disk), it is when next shown.
    let _ = measured(blobs, kept, pair);
}

/// Runs queued jobs one by one until `queue` is closed and empty.
fn work(queue: &Queue, measure: fn(&Path, &Path, &(String, String))) {
    loop {
        let job = {
            let mut state = queue.state.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(job) = state.0.pop_front() {
                    break job;
                }
                if state.2 {
                    return;
                }
                state = queue.wake.wait(state).unwrap_or_else(|e| e.into_inner());
            }
        };
        measure(&job.0, &job.1, &job.2);
        let mut state = queue.state.lock().unwrap_or_else(|e| e.into_inner());
        state.1.remove(&job);
    }
}

/// Fills the selected comparisons with known differences (ADR 0020).
/// Reports size changes immediately and reads the rest from the cache.
/// Queues missing pairs when `process` has a background worker.
pub(crate) fn fill<'a>(
    process: &Process,
    comparisons: impl Iterator<Item = &'a mut Compared>,
) -> Result<(), Refusal> {
    let kept = beside(process, "differences")?;
    let unknown: Vec<_> = comparisons.filter_map(|one| known(&kept, one)).collect();
    if !unknown.is_empty()
        && let Some(worker) = &process.differences
    {
        worker.enqueue(blobs(process)?, kept, unknown);
    }
    Ok(())
}

/// Whether an eye finds `image`, whose blob the store may not hold yet,
/// different from the version `before` of its picture, measured now.
pub(crate) fn apart(process: &Process, before: Version, image: &Read<'_>) -> Result<bool, Refusal> {
    let mut compared = Compared {
        version: Version {
            sha256: image.sha256.clone(),
            width: image.width,
            height: image.height,
            ..before.clone()
        },
        baseline: Some(before),
        difference: None,
    };
    measure_now(process, &mut compared, Some(image.bytes))?;
    Ok(differs(&compared))
}

/// Fills in `compared` with its difference now, measured here when it is not
/// kept: for an answer read once, which cannot wait for the next. `drawn` is
/// its version's bytes, where the store may not hold them yet.
pub(crate) fn measure_now(
    process: &Process,
    compared: &mut Compared,
    drawn: Option<&[u8]>,
) -> Result<(), Refusal> {
    let kept = beside(process, "differences")?;
    if let Some(pair) = known(&kept, compared) {
        // Not kept (a full disk), it is measured again.
        (compared.difference, _) = keep(&blobs(process)?, &kept, &pair, drawn);
    }
    Ok(())
}

/// Fills in `compared` with its difference where that is known: by its
/// sizes, or as `kept` holds it; else answers the pair to measure.
fn known(kept: &Path, compared: &mut Compared) -> Option<(String, String)> {
    let (baseline, version) = (compared.baseline.as_ref()?, &compared.version);
    if (baseline.width, baseline.height) != (version.width, version.height) {
        compared.difference = Some(Difference::Resized);
        return None;
    }
    let pair = (baseline.sha256.clone(), version.sha256.clone());
    match read(kept, &pair) {
        Some(difference) => {
            compared.difference = difference;
            None
        }
        None => Some(pair),
    }
}

/// Measures `pair` from its blobs in `blobs`, the second from `drawn` when
/// given, and keeps it in `kept`: its difference, none when one of the two
/// could not be decoded, and whether it was kept.
fn keep(
    blobs: &Path,
    kept: &Path,
    pair: &(String, String),
    drawn: Option<&[u8]>,
) -> (Option<Difference>, Result<(), Refusal>) {
    let before = pixels(&blobs.join(&pair.0));
    let after = drawn.map_or_else(|| pixels(&blobs.join(&pair.1)), decoded);
    let difference = before.zip(after).map(|(a, b)| measure(&a, &b));
    let json = serde_json::to_vec(&difference).unwrap_or_default();
    (difference, stored(kept, &name(pair), &json))
}

/// The file `pair` is kept in, in `kept`.
fn name((before, after): &(String, String)) -> String {
    format!("{before}-{after}")
}

/// What `kept` holds of `pair`: none when it is not measured yet; within,
/// none when one of the two could not be decoded.
fn read(kept: &Path, pair: &(String, String)) -> Option<Option<Difference>> {
    let bytes = std::fs::read(kept.join(name(pair))).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Removes a `.claim` file when measurement finishes or returns early.
struct Claim(PathBuf);

impl Drop for Claim {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Measures `pair` from its blobs in `blobs`, and keeps it in `kept`,
/// unless it is kept, or another is measuring it.
fn measured(blobs: &Path, kept: &Path, pair: &(String, String)) -> Result<(), Refusal> {
    let name = name(pair);
    if kept.join(&name).exists() {
        return Ok(());
    }
    std::fs::create_dir_all(kept).map_err(|error| crate::io(kept, &error))?;
    let Some(_claim) = claimed(kept.join(format!(".{name}.claim"))) else {
        return Ok(());
    };
    measure_claimed(blobs, kept, pair, &name)
}

/// Measures `pair` after its claim is held, skipping if another finished
/// writing `name` before the claim was acquired.
fn measure_claimed(
    blobs: &Path,
    kept: &Path,
    pair: &(String, String),
    name: &str,
) -> Result<(), Refusal> {
    if kept.join(name).exists() {
        return Ok(());
    }
    keep(blobs, kept, pair, None).1
}

/// `claim`, made: none when another made it and is not past
/// [`ABANDONED`].
fn claimed(claim: PathBuf) -> Option<Claim> {
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&claim);
    if made.is_ok() {
        return Some(Claim(claim));
    }
    let age = std::fs::metadata(&claim)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok());
    match age {
        Some(age) if age < ABANDONED => None,
        // Taken over, its time made now.
        _ => std::fs::write(&claim, b"").ok().map(|()| Claim(claim)),
    }
}

/// Whether no pixel of the picture `drawn` holds differs visibly from the
/// blob `kept` in `blobs`, both the same size (ADR 0034); not when either
/// cannot be read or decoded.
pub(crate) fn unseen(blobs: &Path, kept: &str, drawn: &[u8]) -> bool {
    let before = pixels(&blobs.join(kept));
    let difference = before.zip(decoded(drawn)).map(|(a, b)| measure(&a, &b));
    difference == Some(Difference::Unseen)
}

/// The pixels of the picture in `file`, upright; none when it cannot be
/// read or decoded.
fn pixels(file: &Path) -> Option<Pixels> {
    decoded(&std::fs::read(file).ok()?)
}

/// The pixels of the picture `bytes` hold, upright; none when they cannot be
/// decoded.
fn decoded(bytes: &[u8]) -> Option<Pixels> {
    let (picture, _) = thumbnail::decoded(bytes).ok()?;
    let rgba = picture.into_rgba8();
    Some(Pixels::new(rgba.dimensions(), rgba.into_raw()))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, SystemTime};

    use super::{ABANDONED, Worker, measure_claimed, measured, name};
    use crate::Process;

    /// Measures `pair` with a claim on it made `age` ago, in a directory of
    /// its own: whether the pair was kept, and whether the claim is left.
    fn measured_past(age: Duration, test: &str) -> (bool, bool) {
        let root =
            std::env::temp_dir().join(format!("lightbox-difference-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (blobs, kept) = (root.join("blobs"), root.join("differences"));
        std::fs::create_dir_all(&kept).unwrap();
        let pair = ("aa".to_owned(), "bb".to_owned());
        let claim = kept.join(format!(".{}.claim", name(&pair)));
        let file = std::fs::File::create(&claim).unwrap();
        file.set_modified(SystemTime::now() - age).unwrap();
        measured(&blobs, &kept, &pair).unwrap();
        let answer = (kept.join(name(&pair)).exists(), claim.exists());
        std::fs::remove_dir_all(&root).unwrap();
        answer
    }

    #[test]
    fn a_pair_another_is_measuring_is_left_to_it() {
        assert_eq!(measured_past(ABANDONED / 2, "live"), (false, true));
    }

    #[test]
    fn a_claim_left_past_abandoned_is_taken_over_and_the_pair_kept() {
        let past = ABANDONED + ABANDONED / 2;
        assert_eq!(measured_past(past, "abandoned"), (true, false));
    }

    #[test]
    fn a_pair_written_before_the_claim_was_taken_is_not_recomputed() {
        let root =
            std::env::temp_dir().join(format!("lightbox-difference-toctou-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (blobs, kept) = (root.join("blobs"), root.join("differences"));
        std::fs::create_dir_all(&kept).unwrap();
        let pair = ("aa".to_owned(), "bb".to_owned());
        let file = name(&pair);
        let sentinel = br#"{"kind":"unseen"}"#;
        std::fs::write(kept.join(&file), sentinel).unwrap();
        // Blobs do not exist; recomputing would overwrite the sentinel with `null`.
        measure_claimed(&blobs, &kept, &pair, &file).unwrap();
        assert_eq!(std::fs::read(kept.join(&file)).unwrap(), sentinel);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn concurrent_enqueue_uses_one_worker_thread_and_deduplicates_in_flight_pairs() {
        static ACTIVE: AtomicUsize = AtomicUsize::new(0);
        static MAX_ACTIVE: AtomicUsize = AtomicUsize::new(0);
        static CALLS: AtomicUsize = AtomicUsize::new(0);

        fn record(_: &Path, _: &Path, _: &(String, String)) {
            let now = ACTIVE.fetch_add(1, Ordering::SeqCst) + 1;
            MAX_ACTIVE.fetch_max(now, Ordering::SeqCst);
            CALLS.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(5));
            ACTIVE.fetch_sub(1, Ordering::SeqCst);
        }

        ACTIVE.store(0, Ordering::SeqCst);
        MAX_ACTIVE.store(0, Ordering::SeqCst);
        CALLS.store(0, Ordering::SeqCst);

        let worker = Worker::with(record);
        assert_eq!(format!("{worker:?}"), "Worker(..)");
        let pairs: Vec<(String, String)> = (0..6)
            .map(|i| (format!("before-{i}"), format!("after-{i}")))
            .collect();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                let worker = worker.clone();
                let pairs = pairs.clone();
                scope.spawn(move || {
                    worker.enqueue(PathBuf::from("b"), PathBuf::from("k"), pairs);
                });
            }
        });
        for _ in 0..200 {
            if CALLS.load(Ordering::SeqCst) >= pairs.len() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        worker.stop();
        // Enqueue after close is ignored.
        worker.enqueue(PathBuf::from("b"), PathBuf::from("k"), pairs.clone());
        assert_eq!(MAX_ACTIVE.load(Ordering::SeqCst), 1);
        assert_eq!(CALLS.load(Ordering::SeqCst), pairs.len());
    }

    /// A measure that takes a while: counts each start and each end, so a
    /// test sees whether a stop waited for it.
    static STARTED: AtomicUsize = AtomicUsize::new(0);
    static ENDED: AtomicUsize = AtomicUsize::new(0);
    fn slow(_: &Path, _: &Path, _: &(String, String)) {
        STARTED.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(100));
        ENDED.fetch_add(1, Ordering::SeqCst);
    }

    /// Starts a worker on one slow pair and returns once it is in flight,
    /// with the count of ends before it.
    fn in_flight() -> (Worker, usize) {
        let ended = ENDED.load(Ordering::SeqCst);
        let started = STARTED.load(Ordering::SeqCst);
        let worker = Worker::with(slow);
        let pair = vec![("a".to_owned(), format!("b-{started}"))];
        worker.enqueue(PathBuf::from("b"), PathBuf::from("k"), pair);
        while STARTED.load(Ordering::SeqCst) == started {
            std::thread::yield_now();
        }
        (worker, ended)
    }

    #[test]
    fn stopping_a_serving_process_waits_for_its_in_flight_measurement() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let (worker, ended) = in_flight();
        let mut process = Process::new(None);
        process.differences = Some(worker);
        process.stop();
        assert_eq!(ENDED.load(Ordering::SeqCst), ended + 1);
    }

    #[test]
    fn dropping_the_last_worker_handle_waits_for_its_in_flight_measurement() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let (worker, ended) = in_flight();
        drop(worker);
        assert_eq!(ENDED.load(Ordering::SeqCst), ended + 1);
    }

    /// The two tests above share `slow`'s counts.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
}
