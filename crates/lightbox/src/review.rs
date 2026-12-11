//! `lightbox review`: the batch added and a review of it opened, its page
//! shown to the person, then the review asked after until they submit it
//! or the timeout passes.

use std::time::{Duration, Instant};

use lightbox_core::{Answer, Batch, Refusal, Request};

/// How long `review` waits between two askings.
const POLL: Duration = Duration::from_millis(500);

/// How long `review` keeps retrying consecutive transient `serve` outages
/// (`unreachable` or `server_outdated` during an upgrade restart) before
/// failing. Covers `NOTICED` + `DRAIN` + launchd's `ThrottleInterval`.
const RETRY_WINDOW: Duration = Duration::from_secs(35);

/// The longest pause between two retries during a transient outage.
const RETRY_CAP: Duration = Duration::from_secs(2);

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
    poll_until(
        transport,
        waiting.waiting,
        timeout,
        Duration::from_secs(seconds),
        POLL,
        RETRY_WINDOW,
        RETRY_CAP,
    )
}

/// Whether `answer` is a transient refusal expected during a `serve`
/// restart: `unreachable` while the listener is down, or `server_outdated`
/// before an upgraded `serve` finishes restarting.
fn transient(answer: &Answer) -> bool {
    match answer {
        Answer::Runtime(refused) => refused
            .faults
            .first()
            .is_some_and(|fault| fault.code == "unreachable"),
        Answer::Refused { faults, .. } => faults
            .first()
            .is_some_and(|fault| fault.code == Refusal::ServerOutdated),
        _ => false,
    }
}

/// Polls `Request::Awaited` for `review` until it is submitted, `limit`
/// passes, a non-transient error arrives, or consecutive transient errors
/// outlast `retry_window`.
fn poll_until(
    transport: &dyn Fn(Request) -> Answer,
    review: i64,
    timeout: &str,
    limit: Duration,
    poll: Duration,
    retry_window: Duration,
    retry_cap: Duration,
) -> Answer {
    let deadline = Instant::now() + limit;
    let mut outage: Option<(Instant, Duration)> = None;
    loop {
        match transport(Request::Awaited { review }) {
            Answer::Waiting(_) => {
                outage = None;
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Answer::timed_out(review, timeout);
                }
                std::thread::sleep(left.min(poll));
            }
            answered if transient(&answered) => {
                let now = Instant::now();
                let (since, delay) = match outage {
                    Some((since, delay)) => (since, (delay * 2).min(retry_cap)),
                    None => (now, poll),
                };
                outage = Some((since, delay));
                let left = deadline.saturating_duration_since(now);
                let window = (since + retry_window).saturating_duration_since(now);
                let wait = left.min(window);
                if wait.is_zero() {
                    return answered;
                }
                std::thread::sleep(wait.min(delay));
            }
            answered => return answered,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::Duration;

    use lightbox_core::{Answer, Fault, Refusal, Waiting};

    use super::poll_until;

    fn unreachable() -> Answer {
        Answer::from(agent_cli_runtime::Refusal::Unreachable {
            server: String::from("http://127.0.0.1:7878"),
            message: String::from("connection refused"),
        })
    }

    fn outdated() -> Answer {
        Answer::refused(vec![Fault::new(
            Refusal::ServerOutdated,
            String::from("older release"),
            String::from("wait"),
        )])
    }

    fn feedback() -> Answer {
        Answer::Feedback {
            feedback: Vec::new(),
            summaries: Vec::new(),
            texts: Vec::new(),
        }
    }

    #[test]
    fn poll_survives_transient_unreachable_and_server_outdated_then_returns_feedback() {
        let step = Cell::new(0usize);
        let answer = poll_until(
            &|_| {
                let current = step.get();
                step.set(current + 1);
                match current {
                    0 => Answer::Waiting(Waiting {
                        waiting: 7,
                        batch: 3,
                    }),
                    1 | 2 => unreachable(),
                    3 => outdated(),
                    4 => Answer::Waiting(Waiting {
                        waiting: 7,
                        batch: 3,
                    }),
                    _ => feedback(),
                }
            },
            7,
            "5s",
            Duration::from_secs(5),
            Duration::from_millis(5),
            Duration::from_millis(200),
            Duration::from_millis(20),
        );
        assert_eq!(answer, feedback());
        assert_eq!(step.get(), 6);
    }

    #[test]
    fn poll_stops_after_retry_window_on_persistent_outage_and_immediately_on_other_refusals() {
        let answer = poll_until(
            &|_| unreachable(),
            7,
            "5s",
            Duration::from_secs(5),
            Duration::from_millis(5),
            Duration::from_millis(25),
            Duration::from_millis(10),
        );
        assert!(matches!(answer, Answer::Runtime(_)), "{answer:?}");

        let calls = Cell::new(0usize);
        let not_found = Answer::refused(vec![Fault::new(
            Refusal::NotFound,
            String::from("gone"),
            String::from("check"),
        )]);
        let answer = poll_until(
            &|_| {
                calls.set(calls.get() + 1);
                not_found.clone()
            },
            7,
            "5s",
            Duration::from_secs(5),
            Duration::from_millis(5),
            Duration::from_millis(200),
            Duration::from_millis(20),
        );
        assert_eq!(answer, not_found);
        assert_eq!(calls.get(), 1);
    }
}
