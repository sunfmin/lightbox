//! `lightbox review`: the batch added and a review of it opened, its page
//! shown to the person, then the review asked after until they submit it
//! or the timeout passes.

use std::time::{Duration, Instant};

use lightbox_core::{Answer, Batch, Request};

/// How long `review` waits between two askings.
const POLL: Duration = Duration::from_millis(500);

/// Adds `batch` and opens a review of it through `transport`, shows its
/// page, under `pages`, then asks after the review until the person
/// submits it, answering its feedback, or `timeout` (`--timeout`, `seconds`
/// of it) passes. Which review it waits for, and its page, it says on
/// stderr, one JSON line, before it waits.
pub fn wait(
    transport: &dyn Fn(Request) -> Answer,
    batch: Batch,
    pages: &str,
    (timeout, seconds): (&str, u64),
) -> Answer {
    let waiting = match transport(Request::Review { batch }) {
        Answer::Waiting(waiting) => waiting,
        other => return other,
    };
    let url = lightbox_core::agent::page(pages, Some(waiting.batch));
    let orca = crate::show(&url);
    let said = serde_json::json!({
        "waiting": waiting.waiting, "batch": waiting.batch, "url": url, "orca": orca,
    });
    eprintln!("{said}");
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        match transport(Request::Awaited {
            review: waiting.waiting,
        }) {
            Answer::Waiting(_) => {}
            answered => return answered,
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Answer::timed_out(waiting.waiting, timeout);
        }
        std::thread::sleep(left.min(POLL));
    }
}
